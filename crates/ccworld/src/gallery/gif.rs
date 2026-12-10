//! A `GIF89a` encoder for gallery frames: looping, one delay for every frame, exact colours
//! whenever 256 are enough, else a median-cut palette of the frames' own colours; LZW by hand.
//!
//! Must not know: where frames come from or where the bytes go.

use std::collections::BTreeMap;

use super::{Rgb, RgbFrame};

#[cfg(test)]
mod tests;

/// The LZW clear code for a minimum code size of 8.
const CLEAR: u16 = 256;
/// The LZW end-of-information code.
const END: u16 = 257;
/// The first code the LZW table hands out.
const FIRST: u16 = 258;
/// GIF codes are at most 12 bits, so the table holds at most this many.
const MAX_CODES: u16 = 4096;
/// The most colours a GIF colour table holds.
const TABLE: usize = 256;
/// The largest mean error, per channel, a shared adaptive palette may cause.
const MEAN_BOUND: u64 = 3;
/// The largest error in any channel of any pixel a shared adaptive palette may cause.
const MAX_BOUND: u8 = 12;

/// A colour table and the index of each colour the frames use: the colour itself when the
/// table is exact, its nearest entry when the table is adaptive.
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

/// Channel `axis` of `c`: 0 red, 1 green, 2 blue.
fn channel(c: Rgb, axis: usize) -> u8 {
    match axis {
        0 => c.r,
        1 => c.g,
        _ => c.b,
    }
}

impl Palette {
    /// Adds the colours of `px` not yet in the table; false once more than 256 would be needed.
    fn add(&mut self, px: &[Rgb]) -> bool {
        let mut last = None;
        for &c in px {
            // Neighbouring pixels are mostly equal, and a map lookup is dear in a debug build.
            if last == Some(c) || self.index.contains_key(&key(c)) {
                last = Some(c);
                continue;
            }
            last = Some(c);
            let Ok(i) = u8::try_from(self.colours.len()) else {
                return false;
            };
            self.index.insert(key(c), i);
            self.colours.push(c);
        }
        true
    }

    /// The exact table of `px`, or `None` when it uses more than 256 colours.
    fn exact(px: &[Rgb]) -> Option<Palette> {
        let mut p = Palette::default();
        p.add(px).then_some(p)
    }

    /// A median-cut table of at most `most` colours for every pixel of `frames`, each colour
    /// mapped to its nearest entry, and whether that keeps within `MEAN_BOUND` and `MAX_BOUND`.
    fn adaptive(frames: &[&[Rgb]], most: usize) -> (Palette, bool) {
        let hist = histogram(frames);
        let colours = median_cut(hist.clone(), most);
        let (mut sum, mut max, mut total) = ([0_u64; 3], 0, 0);
        let mut index = BTreeMap::new();
        for (c, n) in hist {
            let (i, near) = nearest(&colours, c);
            index.insert(key(c), i);
            for (axis, s) in sum.iter_mut().enumerate() {
                let err = channel(c, axis).abs_diff(channel(near, axis));
                *s += u64::from(err) * n;
                max = max.max(err);
            }
            total += n;
        }
        let ok = max <= MAX_BOUND && sum.iter().all(|&s| s <= MEAN_BOUND * total);
        (Palette { colours, index }, ok)
    }

    fn indices(&self, px: &[Rgb]) -> Vec<u8> {
        let mut last: Option<(Rgb, u8)> = None;
        px.iter()
            .map(|c| match last {
                Some((l, i)) if l == *c => i,
                _ => {
                    let i = self.index.get(&key(*c)).copied().unwrap_or(0);
                    last = Some((*c, i));
                    i
                }
            })
            .collect()
    }
}

/// Every distinct colour of `frames` with its pixel count, in key order.
fn histogram(frames: &[&[Rgb]]) -> Vec<(Rgb, u64)> {
    let mut counts = BTreeMap::new();
    for px in frames {
        let mut at = 0;
        while let Some(&c) = px.get(at) {
            let run = px[at..].iter().take_while(|p| **p == c).count();
            counts.entry(key(c)).or_insert((c, 0)).1 += run as u64;
            at += run;
        }
    }
    counts.into_values().collect()
}

/// The channel along which `colours` spread widest, and that spread; the lower channel wins a
/// tie.
fn widest(colours: &[(Rgb, u64)]) -> (usize, u8) {
    let mut best = (0, 0);
    for axis in 0..3 {
        let values = colours.iter().map(|(c, _)| channel(*c, axis));
        let spread = values.clone().max().unwrap_or(0) - values.min().unwrap_or(0);
        if spread > best.1 {
            best = (axis, spread);
        }
    }
    best
}

/// The pixel-weighted mean of `colours`, rounded to nearest.
fn mean(colours: &[(Rgb, u64)]) -> Rgb {
    let total = colours.iter().map(|(_, n)| n).sum::<u64>().max(1);
    let avg = |axis| {
        let sum: u64 = colours
            .iter()
            .map(|(c, n)| u64::from(channel(*c, axis)) * n)
            .sum();
        u8::try_from((sum + total / 2) / total).unwrap_or(u8::MAX)
    };
    Rgb::new(avg(0), avg(1), avg(2))
}

/// The index of the entry of `table` nearest `c` by squared distance, the lowest on a tie,
/// and that entry.
fn nearest(table: &[Rgb], c: Rgb) -> (u8, Rgb) {
    let mut best = (0, table.first().copied().unwrap_or_default(), u32::MAX);
    let square = |a: u8, b: u8| u32::from(a.abs_diff(b)).pow(2);
    for (i, &t) in (0..=u8::MAX).zip(table) {
        let d = square(c.r, t.r) + square(c.g, t.g) + square(c.b, t.b);
        if d < best.2 {
            best = (i, t, d);
        }
    }
    (best.0, best.1)
}

/// At most `most` colours standing for `hist`, by median cut. The box with the widest channel
/// (the earliest box on a tie) is sorted along that channel, ties by colour key, and split
/// where its pixel count first reaches half, until there are `most` boxes or none holds two
/// colours. Each box gives its pixel-weighted mean.
fn median_cut(mut hist: Vec<(Rgb, u64)>, most: usize) -> Vec<Rgb> {
    // A box is a range of `hist` with its widest channel and spread.
    let mut boxes = vec![(0, hist.len(), widest(&hist))];
    while boxes.len() < most {
        let mut pick = 0;
        for (i, b) in boxes.iter().enumerate() {
            if b.2.1 > boxes.get(pick).map_or(0, |p| p.2.1) {
                pick = i;
            }
        }
        let Some(&(start, end, (axis, spread))) = boxes.get(pick) else {
            break;
        };
        if spread == 0 {
            break;
        }
        let part = hist.get_mut(start..end).unwrap_or_default();
        part.sort_unstable_by_key(|(c, _)| (channel(*c, axis), key(*c)));
        let total: u64 = part.iter().map(|(_, n)| n).sum();
        let mut seen = 0;
        let before_half = part
            .iter()
            .take_while(|(_, n)| {
                seen += n;
                seen * 2 < total
            })
            .count();
        // A spread above zero means at least two colours, so both sides keep one.
        let cut = start + (before_half + 1).clamp(1, end - start - 1);
        let side = |s, e| widest(hist.get(s..e).unwrap_or_default());
        let (left, right) = ((start, cut, side(start, cut)), (cut, end, side(cut, end)));
        if let Some(b) = boxes.get_mut(pick) {
            *b = left;
        }
        boxes.push(right);
    }
    boxes
        .iter()
        .map(|&(s, e, _)| mean(hist.get(s..e).unwrap_or_default()))
        .collect()
}

/// The global table, if any, and each frame's local table, if any. All frames share one exact
/// table when 256 colours cover them all. Otherwise a frame of at most 256 colours keeps an
/// exact table of its own, and the rest share one median-cut table when it keeps within the
/// error bounds over all of them, so their colours do not flicker; else each gets its own.
fn tables(frames: &[RgbFrame]) -> (Option<Palette>, Vec<Option<Palette>>) {
    let mut global = Palette::default();
    if frames.iter().all(|f| global.add(&f.px)) {
        return (Some(global), frames.iter().map(|_| None).collect());
    }
    let mut local: Vec<Option<Palette>> = frames.iter().map(|f| Palette::exact(&f.px)).collect();
    let wide: Vec<&[Rgb]> = frames
        .iter()
        .zip(&local)
        .filter(|(_, l)| l.is_none())
        .map(|(f, _)| f.px.as_slice())
        .collect();
    if wide.is_empty() {
        return (None, local);
    }
    let (shared, ok) = Palette::adaptive(&wide, TABLE);
    if ok {
        return (Some(shared), local);
    }
    for (l, f) in local.iter_mut().zip(frames) {
        if l.is_none() {
            *l = Some(Palette::adaptive(&[&f.px], TABLE).0);
        }
    }
    (None, local)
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
/// a second. The screen is the first frame's size, and every frame should be that size. A
/// frame of at most 256 colours shows them exactly. Past that its colours come from a
/// median-cut palette, shared by all such frames when that keeps every channel's mean error
/// within `MEAN_BOUND` and every error within `MAX_BOUND`. The same frames give the same bytes.
pub fn encode_gif(frames: &[RgbFrame], delay_cs: u16) -> Vec<u8> {
    let (width, height) = frames.first().map_or((0, 0), |f| (f.width, f.height));
    let (global, local) = tables(frames);
    let mut out = b"GIF89a".to_vec();
    push_u16(&mut out, width);
    push_u16(&mut out, height);
    // Global table flag, 8 bits per primary, table size 2^(7+1); background 0; square pixels.
    out.extend_from_slice(&[if global.is_some() { 0xF7 } else { 0x70 }, 0, 0]);
    if let Some(g) = &global {
        push_table(&mut out, &g.colours);
    }
    out.extend_from_slice(b"\x21\xFF\x0BNETSCAPE2.0\x03\x01\x00\x00\x00");
    for (f, local) in frames.iter().zip(&local) {
        // Graphic control: leave the frame in place, no transparency.
        out.extend_from_slice(&[0x21, 0xF9, 4, 0x04]);
        push_u16(&mut out, delay_cs);
        out.extend_from_slice(&[0, 0, 0x2C, 0, 0, 0, 0]);
        push_u16(&mut out, f.width);
        push_u16(&mut out, f.height);
        // `tables` gives every frame a local table or a global one to use.
        let table = local.as_ref().or(global.as_ref());
        if let Some(l) = local {
            out.push(0x87);
            push_table(&mut out, &l.colours);
        } else {
            out.push(0);
        }
        let indices = table.map_or_default(|t| t.indices(&f.px));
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
