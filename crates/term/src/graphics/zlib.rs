//! A picture's device pixels as a zlib stream (RFC 1950) of one deflate block with the fixed
//! codes (RFC 1951), which is what the graphics protocol's `o=z` takes. No general
//! compressor: a picture enlarged to the cells is runs of one pixel across and rows repeated
//! down, and only those two repeats are looked for. A ship of 28 x 24 picture pixels in
//! cells of 20 x 40 is 268,800 bytes and leaves here as about 6,000.
//!
//! Must not know: what a picture shows, or the commands it is sent in.

use super::Picture;

#[cfg(test)]
mod tests;

/// The least length each length code stands for, from code 257 on.
const LENGTHS: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
/// The extra bits after each length code.
const LENGTH_BITS: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
/// The least distance each distance code stands for.
const DISTANCES: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
/// The extra bits after each distance code.
const DISTANCE_BITS: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
/// The longest copy one code makes.
const LONGEST: usize = 258;
/// The shortest copy a code can make.
const SHORTEST: usize = 3;
/// How far back a copy can reach.
const WINDOW: usize = 32_768;
/// The end of the block.
const END: u32 = 256;
/// The checksum's modulus.
const ADLER: u32 = 65_521;
/// The most bytes summed before the sums are reduced: more would overflow 32 bits.
const UNREDUCED: usize = 5_552;

/// A stream of bits, the first in the lowest bit of each byte.
#[derive(Default)]
struct Bits {
    out: Vec<u8>,
    held: u32,
    count: u32,
}

impl Bits {
    /// Appends the lowest `count` bits of `value`, lowest first: at most 13.
    fn bits(&mut self, value: u32, count: u32) {
        self.held |= value << self.count;
        self.count += count;
        while self.count >= 8 {
            self.out.push(self.held.to_le_bytes()[0]);
            self.held >>= 8;
            self.count -= 8;
        }
    }

    /// Appends a code of `count` bits, highest bit first, as the format packs its codes.
    fn code(&mut self, value: u32, count: u32) {
        self.bits(value.reverse_bits() >> (32 - count), count);
    }

    /// Appends a literal byte, the end of the block or a length code, in the fixed codes.
    fn symbol(&mut self, symbol: u32) {
        match symbol {
            0..=143 => self.code(0x30 + symbol, 8),
            144..=255 => self.code(0x190 + symbol - 144, 9),
            256..=279 => self.code(symbol - 256, 7),
            _ => self.code(0xc0 + symbol - 280, 8),
        }
    }

    /// Appends `bytes` as they are.
    fn literal(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.symbol(u32::from(byte));
        }
    }

    /// Appends a copy of the `length` bytes that begin `distance` back; `length` is at least
    /// `SHORTEST` and `distance` at most `WINDOW`. A copy may run into its own output.
    fn copy(&mut self, distance: usize, length: usize) {
        let below = |table: &[u16], value: usize| {
            let at = table.iter().rposition(|&least| usize::from(least) <= value);
            let at = at.unwrap_or(0);
            let extra = value.saturating_sub(usize::from(table[at]));
            (at, u32::try_from(extra).unwrap_or(0))
        };
        let mut left = length;
        while left > 0 {
            let mut take = left.min(LONGEST);
            // What is left over must itself be long enough to copy.
            if (1..SHORTEST).contains(&(left - take)) {
                take -= SHORTEST;
            }
            let (code, extra) = below(&LENGTHS, take);
            self.symbol(257 + u32::try_from(code).unwrap_or(0));
            self.bits(extra, u32::from(LENGTH_BITS[code]));
            let (code, extra) = below(&DISTANCES, distance);
            self.code(u32::try_from(code).unwrap_or(0), 5);
            self.bits(extra, u32::from(DISTANCE_BITS[code]));
            left -= take;
        }
    }

    /// Appends one row of pixels of four bytes: each pixel that differs from the one before
    /// as it is, and a run of one pixel as a copy of the first.
    fn row(&mut self, row: &[u8]) {
        let mut pixels = row.chunks(4).peekable();
        while let Some(pixel) = pixels.next() {
            self.literal(pixel);
            let mut same = 0;
            while pixels.next_if(|next| *next == pixel).is_some() {
                same += pixel.len();
            }
            if same >= SHORTEST {
                self.copy(pixel.len(), same);
            }
        }
    }
}

/// Adler-32 of every byte given so far.
struct Sum(u32, u32);

impl Sum {
    fn add(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(UNREDUCED) {
            for &byte in part {
                self.0 += u32::from(byte);
                self.1 += self.0;
            }
            self.0 %= ADLER;
            self.1 %= ADLER;
        }
    }
}

/// The device pixels of `picture` for cells of `cell` device pixels, as a zlib stream.
pub(super) fn pack(picture: &Picture, cell: (u16, u16)) -> Vec<u8> {
    let mut bits = Bits {
        // Deflate with a 32 KiB window, fastest: a header a decoder accepts for any block.
        out: vec![0x78, 0x01],
        ..Bits::default()
    };
    // The last block, of the fixed codes.
    bits.bits(1, 1);
    bits.bits(1, 2);
    let mut sum = Sum(1, 0);
    let mut last: Vec<u8> = Vec::new();
    picture.rows(cell, &mut |row, times| {
        for nth in 0..times {
            sum.add(row);
            let again = (nth > 0 || last == row) && (SHORTEST..=WINDOW).contains(&row.len());
            if again {
                bits.copy(row.len(), row.len());
            } else {
                bits.row(row);
            }
        }
        if times > 0 {
            last.clear();
            last.extend_from_slice(row);
        }
    });
    bits.symbol(END);
    // Up to the next whole byte.
    bits.bits(0, 7);
    let mut out = bits.out;
    out.extend_from_slice(&((sum.1 << 16) | sum.0).to_be_bytes());
    out
}
