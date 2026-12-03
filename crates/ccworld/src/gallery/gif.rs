//! A `GIF89a` encoder for gallery frames: looping, one delay for every frame, exact colours
//! whenever 256 are enough, LZW by hand.
//!
//! Must not know: where frames come from or where the bytes go.

use std::collections::BTreeMap;

use super::{Rgb, RgbFrame};

/// The LZW clear code for a minimum code size of 8.
const CLEAR: u16 = 256;
/// The LZW end-of-information code.
const END: u16 = 257;
/// The first code the LZW table hands out.
const FIRST: u16 = 258;
/// GIF codes are at most 12 bits, so the table holds at most this many.
const MAX_CODES: u16 = 4096;

/// An exact colour table: colours in first-seen order and each one's index.
#[derive(Default)]
struct Palette {
    /// The colours, at most 256.
    colours: Vec<Rgb>,
    /// Colour key to index in `colours`.
    index: BTreeMap<u32, u8>,
}

fn key(c: Rgb) -> u32 {
    u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b)
}

impl Palette {
    /// Adds the colours of `px` not yet in the table; false once more than 256 would be needed.
    fn add(&mut self, px: &[Rgb]) -> bool {
        for &c in px {
            if self.index.contains_key(&key(c)) {
                continue;
            }
            let Ok(i) = u8::try_from(self.colours.len()) else {
                return false;
            };
            self.index.insert(key(c), i);
            self.colours.push(c);
        }
        true
    }

    fn indices(&self, px: &[Rgb]) -> Vec<u8> {
        px.iter()
            .map(|c| self.index.get(&key(*c)).copied().unwrap_or(0))
            .collect()
    }
}

/// The fixed 3-3-2 index of `c`, for a frame with more than 256 colours.
pub(super) fn quantise(c: Rgb) -> u8 {
    (c.r & 0xE0) | (c.g >> 5) << 2 | c.b >> 6
}

/// The colour each 3-3-2 index stands for, its components spread over 0 to 255.
pub(super) fn table_332() -> Vec<Rgb> {
    (0..=255_u8)
        .map(|i| {
            let (r, g, b) = (i >> 5, (i >> 2) & 7, i & 3);
            Rgb::new(r * 36 + r / 2, g * 36 + g / 2, b * 85)
        })
        .collect()
}

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// Writes `colours` as a 256-entry colour table, padded with black.
fn push_table(out: &mut Vec<u8>, colours: &[Rgb]) {
    for i in 0..256 {
        let c = colours.get(i).copied().unwrap_or_default();
        out.extend_from_slice(&[c.r, c.g, c.b]);
    }
}

/// The GIF file showing `frames` in order, looping forever, each for `delay_cs` hundredths of
/// a second. The screen is the first frame's size, and every frame should be that size. One
/// global colour table when all frames together use at most 256 colours, else a table per
/// frame: exact when that frame uses at most 256, else the 3-3-2 table.
pub fn encode_gif(frames: &[RgbFrame], delay_cs: u16) -> Vec<u8> {
    let (width, height) = frames.first().map_or((0, 0), |f| (f.width, f.height));
    let mut global = Palette::default();
    let global_fits = frames.iter().all(|f| global.add(&f.px));
    let mut out = b"GIF89a".to_vec();
    push_u16(&mut out, width);
    push_u16(&mut out, height);
    // Global table flag, 8 bits per primary, table size 2^(7+1); background 0; square pixels.
    out.extend_from_slice(&[if global_fits { 0xF7 } else { 0x70 }, 0, 0]);
    if global_fits {
        push_table(&mut out, &global.colours);
    }
    out.extend_from_slice(b"\x21\xFF\x0BNETSCAPE2.0\x03\x01\x00\x00\x00");
    for f in frames {
        // Graphic control: leave the frame in place, no transparency.
        out.extend_from_slice(&[0x21, 0xF9, 4, 0x04]);
        push_u16(&mut out, delay_cs);
        out.extend_from_slice(&[0, 0, 0x2C, 0, 0, 0, 0]);
        push_u16(&mut out, f.width);
        push_u16(&mut out, f.height);
        let indices = if global_fits {
            out.push(0);
            global.indices(&f.px)
        } else {
            out.push(0x87);
            let mut local = Palette::default();
            if local.add(&f.px) {
                push_table(&mut out, &local.colours);
                local.indices(&f.px)
            } else {
                push_table(&mut out, &table_332());
                f.px.iter().map(|c| quantise(*c)).collect()
            }
        };
        out.push(8);
        for block in lzw(&indices).chunks(255) {
            out.push(u8::try_from(block.len()).unwrap_or(u8::MAX));
            out.extend_from_slice(block);
        }
        out.push(0);
    }
    out.push(0x3B);
    out
}

/// Packs variable-width codes least significant bit first.
#[derive(Default)]
struct Bits {
    /// The packed bytes.
    out: Vec<u8>,
    /// Bits not yet a whole byte, in the low end.
    acc: u32,
    /// How many bits `acc` holds.
    len: u32,
}

impl Bits {
    fn put(&mut self, code: u16, width: u32) {
        self.acc |= u32::from(code) << self.len;
        self.len += width;
        while self.len >= 8 {
            self.out.push(self.acc.to_le_bytes()[0]);
            self.acc >>= 8;
            self.len -= 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.len > 0 {
            self.out.push(self.acc.to_le_bytes()[0]);
        }
        self.out
    }
}

/// The LZW stream of palette `indices` with a minimum code size of 8, before it is cut into
/// sub-blocks: a clear code first, a clear again whenever the table is full, an end code last.
pub(super) fn lzw(indices: &[u8]) -> Vec<u8> {
    let mut bits = Bits::default();
    // Code for (prefix code, next index); 0 means absent, as no real entry is below FIRST.
    let mut table = vec![0_u16; usize::from(MAX_CODES) * 256];
    let mut width = 9;
    let mut next = FIRST;
    bits.put(CLEAR, width);
    let Some((&first, rest)) = indices.split_first() else {
        bits.put(END, width);
        return bits.finish();
    };
    let mut prefix = u16::from(first);
    for &k in rest {
        let slot = usize::from(prefix) * 256 + usize::from(k);
        let known = table.get(slot).copied().unwrap_or(0);
        if known != 0 {
            prefix = known;
            continue;
        }
        bits.put(prefix, width);
        if next == MAX_CODES {
            bits.put(CLEAR, width);
            table.fill(0);
            width = 9;
            next = FIRST;
        } else {
            if let Some(entry) = table.get_mut(slot) {
                *entry = next;
            }
            next += 1;
            // The decoder adds each entry one code later than this side, so it widens its
            // codes when its table reaches 2^width, which is when this side's passes it.
            if next > 1 << width && width < 12 {
                width += 1;
            }
        }
        prefix = u16::from(k);
    }
    bits.put(prefix, width);
    // Reading that last code the decoder adds one more entry, and may widen before the end code.
    if next == 1 << width && width < 12 {
        width += 1;
    }
    bits.put(END, width);
    bits.finish()
}
