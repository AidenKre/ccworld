use std::fmt::Write;

use super::*;

/// Reads a deflate stream of the fixed codes back.
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn bit(&mut self) -> u32 {
        let bit = (self.data[self.at / 8] >> (self.at % 8)) & 1;
        self.at += 1;
        u32::from(bit)
    }

    /// `count` bits, lowest first.
    fn bits(&mut self, count: u8) -> usize {
        (0..count).fold(0, |value, i| value | (usize::from(self.bit() == 1) << i))
    }

    /// A code of `count` bits, highest first.
    fn code(&mut self, count: u8) -> u32 {
        (0..count).fold(0, |value, _| (value << 1) | self.bit())
    }

    /// The next literal, end or length symbol.
    fn symbol(&mut self) -> u32 {
        let seven = self.code(7);
        if seven <= 0b001_0111 {
            return 256 + seven;
        }
        let eight = (seven << 1) | self.bit();
        match eight {
            0x30..=0xbf => eight - 0x30,
            0xc0..=0xc7 => 280 + eight - 0xc0,
            _ => 144 + ((eight << 1) | self.bit()) - 0x190,
        }
    }
}

/// What the zlib stream `packed` holds, with its header, block and checksum checked.
fn unpack(packed: &[u8]) -> Vec<u8> {
    assert_eq!(packed[..2], [0x78, 0x01]);
    assert_eq!(u16::from_be_bytes([packed[0], packed[1]]) % 31, 0);
    let (body, check) = packed[2..].split_at(packed.len() - 6);
    let mut from = Reader { data: body, at: 0 };
    assert_eq!((from.bits(1), from.bits(2)), (1, 1), "one last fixed block");
    let mut out: Vec<u8> = Vec::new();
    loop {
        let symbol = from.symbol();
        if symbol == END {
            break;
        }
        if let Ok(byte) = u8::try_from(symbol) {
            out.push(byte);
            continue;
        }
        let code = usize::try_from(symbol - 257).unwrap();
        let length = usize::from(LENGTHS[code]) + from.bits(LENGTH_BITS[code]);
        let code = usize::try_from(from.code(5)).unwrap();
        let distance = usize::from(DISTANCES[code]) + from.bits(DISTANCE_BITS[code]);
        assert!((SHORTEST..=LONGEST).contains(&length), "{length}");
        assert!(distance <= out.len() && distance <= WINDOW, "{distance}");
        for _ in 0..length {
            out.push(out[out.len() - distance]);
        }
    }
    assert_eq!(from.at.div_ceil(8), body.len(), "nothing after the block");
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &out {
        a = (a + u32::from(byte)) % ADLER;
        b = (b + a) % ADLER;
    }
    assert_eq!(check, ((b << 16) | a).to_be_bytes());
    out
}

/// The device pixels of `picture`, every row written out.
fn plain(picture: &Picture, cell: (u16, u16)) -> Vec<u8> {
    let mut all = Vec::new();
    picture.rows(cell, &mut |row, times| {
        for _ in 0..times {
            all.extend_from_slice(row);
        }
    });
    all
}

/// A picture with clear pixels, runs of one colour, rows that repeat and pixels that differ
/// from every neighbour.
fn patched(width: u16, height: u16) -> Picture {
    let mut rgba = Vec::new();
    for y in 0..u32::from(height) {
        for x in 0..u32::from(width) {
            let low = |v: u32| u8::try_from(v % 256).unwrap();
            let odd = [low(x * 37), low(y * 91), 7, 128];
            let pixel = match (x / 3 + y / 2) % 5 {
                0 => [0, 0, 0, 0],
                1 => [255, 255, 255, 255],
                2 => [200, 30, 40, 255],
                3 => odd,
                _ => [1, 2, 3, 4],
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    Picture {
        width,
        height,
        rgba,
    }
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn a_small_picture_packs_to_the_bytes_zlib_reads() {
    // Checked with zlib itself, which reads these 25 bytes back as the 36 below.
    let picture = Picture {
        width: 3,
        height: 3,
        rgba: [[1, 2, 3, 255]; 6]
            .into_iter()
            .chain([[0; 4], [9, 8, 7, 6], [9, 8, 7, 6]])
            .flatten()
            .collect(),
    };
    let packed = pack(&picture, (2, 4));
    let hex = packed.iter().fold(String::new(), |mut hex, b| {
        write!(hex, "{b:02x}").unwrap();
        hex
    });
    assert_eq!(hex, "7801636462fe0fc3c86c060606064e0e76361006008e2a065b");
    assert_eq!(unpack(&packed), picture.rgba);
}

#[test]
fn what_is_packed_unpacks_to_the_device_pixels_at_every_cell_size() {
    // Each stream is the one a reference encoder made, which zlib read back whole: its
    // length and a hash of it are pinned here.
    let wants: [((u16, u16), usize, u64); 4] = [
        ((10, 20), 3_161, 1_991_524_784_730_863_004),
        ((11, 21), 3_234, 2_912_460_254_631_800_328),
        ((2, 4), 1_985, 7_339_267_912_706_152_429),
        ((5, 9), 2_429, 2_986_579_648_450_782_088),
    ];
    let picture = patched(70, 12);
    for (cell, length, hash) in wants {
        let packed = pack(&picture, cell);
        assert_eq!(unpack(&packed), plain(&picture, cell), "{cell:?}");
        assert_eq!((packed.len(), fnv(&packed)), (length, hash), "{cell:?}");
    }
}

#[test]
fn a_long_run_is_cut_so_that_no_piece_is_too_short_to_copy() {
    // 65 and 66 pixels of one colour leave 256 and 260 bytes to copy: 260 is 258 and 2, and
    // 2 cannot be copied, so it goes as 255 and 5.
    for width in [2, 64, 65, 66, 67, 130, 131, 400] {
        let run = Picture {
            width,
            height: 1,
            rgba: [9, 8, 7, 6].repeat(usize::from(width)),
        };
        let packed = pack(&run, (2, 4));
        assert_eq!(unpack(&packed), run.rgba, "{width}");
        assert!(packed.len() < 24, "{width}: {}", packed.len());
    }
    let wide = patched(400, 3);
    let packed = pack(&wide, (2, 4));
    assert_eq!(unpack(&packed), wide.rgba);
    assert_eq!(
        (packed.len(), fnv(&packed)),
        (2_812, 14_276_126_646_235_912_066)
    );
}

#[test]
fn a_repeated_row_costs_a_few_bytes_and_a_row_past_the_window_is_written_out() {
    let picture = patched(70, 12);
    let (short, tall) = (pack(&picture, (10, 4)), pack(&picture, (10, 40)));
    // Ten times the rows, each a copy of the one above: 1,400 bytes in 6 codes of 23 bits.
    assert_eq!(
        plain(&picture, (10, 40)).len(),
        10 * plain(&picture, (10, 4)).len()
    );
    assert!(tall.len() - short.len() < 12 * 9 * 18, "{}", tall.len());
    // 9,000 pixels are 36,000 bytes a row, more than a copy reaches back.
    let wide = patched(9_000, 2);
    let packed = pack(&wide, (2, 4));
    assert_eq!(unpack(&packed), wide.rgba);
    assert_eq!(
        (packed.len(), fnv(&packed)),
        (41_904, 12_403_601_840_705_339_329)
    );
}

#[test]
fn the_checksum_is_adler_32() {
    let mut sum = Sum(1, 0);
    sum.add(b"Wiki");
    sum.add(b"pedia");
    assert_eq!((sum.1 << 16) | sum.0, 0x11e6_0398);
    // Past the point where the sums must be reduced.
    let mut long = Sum(1, 0);
    long.add(&vec![255; 20_000]);
    let (mut a, mut b) = (1u64, 0u64);
    for _ in 0..20_000 {
        a = (a + 255) % 65_521;
        b = (b + a) % 65_521;
    }
    assert_eq!((u64::from(long.0), u64::from(long.1)), (a, b));
}

#[test]
fn an_empty_picture_is_an_empty_stream() {
    let none = Picture {
        width: 0,
        height: 0,
        rgba: Vec::new(),
    };
    let packed = pack(&none, (10, 20));
    assert_eq!(unpack(&packed), []);
    assert_eq!(packed, [0x78, 0x01, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]);
}
