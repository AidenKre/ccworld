//! Tests for the gallery's GIF encoder, read back by an independent decoder written here, and
//! for the page and `run`. The encoder's own internals are tested in `gif/tests.rs`, which
//! borrows the decoder from here.

use std::fs;

use super::{
    Entry, Rgb, RgbFrame, delay_cs, encode_gif, readme, registry, run, upscale, write_entries,
};
use crate::testutil::TempDir;

/// A GIF read back: the screen, its tables and every frame.
#[derive(Debug)]
pub(super) struct Gif {
    width: u16,
    height: u16,
    /// The global colour table, if the file has one.
    pub(super) global: Option<Vec<Rgb>>,
    loops: usize,
    /// Byte offset of the loop block and of the first graphic control extension.
    loop_at: Option<usize>,
    first_gce_at: Option<usize>,
    delays: Vec<u16>,
    /// The frames, in order.
    pub(super) frames: Vec<Image>,
    trailer_last: bool,
}

/// One frame read back: its size, its own colour table if any, and its palette indices.
#[derive(Debug)]
pub(super) struct Image {
    width: u16,
    height: u16,
    /// The frame's local colour table, if it has one.
    pub(super) local: Option<Vec<Rgb>>,
    indices: Vec<u8>,
}

impl Image {
    /// The colours this frame shows, through its own table or the global one.
    pub(super) fn colours(&self, gif: &Gif) -> Vec<Rgb> {
        let table = self.local.as_ref().or(gif.global.as_ref()).unwrap();
        self.indices
            .iter()
            .map(|&i| table[usize::from(i)])
            .collect()
    }
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn table(b: &[u8], at: usize, packed: u8) -> (Vec<Rgb>, usize) {
    let n = 2_usize << (packed & 7);
    let t = (0..n)
        .map(|i| Rgb::new(b[at + 3 * i], b[at + 3 * i + 1], b[at + 3 * i + 2]))
        .collect();
    (t, at + 3 * n)
}

fn sub_blocks(b: &[u8], mut at: usize) -> (Vec<u8>, usize) {
    let mut data = Vec::new();
    loop {
        let n = usize::from(b[at]);
        at += 1;
        if n == 0 {
            return (data, at);
        }
        data.extend_from_slice(&b[at..at + n]);
        at += n;
    }
}

/// `b` read back as a GIF, panicking on anything this encoder should not write.
pub(super) fn parse(b: &[u8]) -> Gif {
    assert_eq!(&b[..6], b"GIF89a");
    let mut gif = Gif {
        width: u16_at(b, 6),
        height: u16_at(b, 8),
        global: None,
        loops: 0,
        loop_at: None,
        first_gce_at: None,
        delays: Vec::new(),
        frames: Vec::new(),
        trailer_last: false,
    };
    let mut at = 13;
    if b[10] & 0x80 != 0 {
        let (t, next) = table(b, at, b[10]);
        gif.global = Some(t);
        at = next;
    }
    loop {
        match b[at] {
            0x21 if b[at + 1] == 0xFF => {
                assert_eq!(&b[at + 2..at + 14], b"\x0BNETSCAPE2.0");
                assert_eq!(&b[at + 14..at + 19], [3, 1, 0, 0, 0]);
                gif.loops += 1;
                gif.loop_at.get_or_insert(at);
                at += 19;
            }
            0x21 if b[at + 1] == 0xF9 => {
                assert_eq!((b[at + 2], b[at + 7]), (4, 0));
                gif.first_gce_at.get_or_insert(at);
                gif.delays.push(u16_at(b, at + 4));
                at += 8;
            }
            0x2C => {
                let (width, height, packed) = (u16_at(b, at + 5), u16_at(b, at + 7), b[at + 9]);
                at += 10;
                let mut local = None;
                if packed & 0x80 != 0 {
                    let (t, next) = table(b, at, packed);
                    local = Some(t);
                    at = next;
                }
                assert_eq!(b[at], 8, "minimum code size");
                let (data, next) = sub_blocks(b, at + 1);
                at = next;
                let indices = decode_lzw(&data);
                gif.frames.push(Image {
                    width,
                    height,
                    local,
                    indices,
                });
            }
            0x3B => {
                gif.trailer_last = at == b.len() - 1;
                return gif;
            }
            other => panic!("unexpected block {other:#x} at {at}"),
        }
    }
}

/// A GIF LZW decoder written from the decoder's side, independent of the encoder.
pub(super) fn decode_lzw(data: &[u8]) -> Vec<u8> {
    let (clear, end) = (256_usize, 257_usize);
    let mut out = Vec::new();
    let mut dict: Vec<Vec<u8>> = Vec::new();
    let reset = |dict: &mut Vec<Vec<u8>>| {
        *dict = (0..=255_u8).map(|i| vec![i]).collect();
        dict.extend([Vec::new(), Vec::new()]);
    };
    reset(&mut dict);
    let (mut width, mut pos, mut prev): (usize, usize, Option<Vec<u8>>) = (9, 0, None);
    let mut seen_clear = false;
    loop {
        assert!(
            pos + width <= data.len() * 8,
            "stream ran out before the end code"
        );
        let code = (0..width).fold(0, |acc, i| {
            let bit = usize::from(data[(pos + i) / 8] >> ((pos + i) % 8) & 1);
            acc | bit << i
        });
        pos += width;
        if code == clear {
            reset(&mut dict);
            width = 9;
            prev = None;
            seen_clear = true;
            continue;
        }
        assert!(seen_clear, "the stream starts with a clear code");
        if code == end {
            assert!(data.len() * 8 - pos < 8, "bytes after the end code");
            return out;
        }
        let entry = match (&prev, dict.get(code)) {
            (_, Some(e)) => e.clone(),
            (Some(p), None) if code == dict.len() => [p.clone(), vec![p[0]]].concat(),
            _ => panic!("code {code} out of range at bit {pos}"),
        };
        out.extend_from_slice(&entry);
        if let Some(p) = prev {
            dict.push([p, vec![entry[0]]].concat());
        }
        if dict.len() == 1 << width && width < 12 {
            width += 1;
        }
        prev = Some(entry);
    }
}

fn solid(width: u16, height: u16, c: Rgb) -> RgbFrame {
    RgbFrame {
        width,
        height,
        px: vec![c; usize::from(width) * usize::from(height)],
    }
}

/// Deterministic pseudo-random bytes (a linear congruential generator).
pub(super) fn noise(n: usize, seed: u32) -> Vec<u8> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (s >> 16).to_le_bytes()[0]
        })
        .collect()
}

/// The grey of level `i`.
pub(super) fn grey(i: u8) -> Rgb {
    Rgb::new(i, i, i)
}

#[test]
fn the_header_names_the_version_and_size_and_the_file_ends_with_the_trailer() {
    let gif = encode_gif(&[solid(300, 2, grey(9))], 10);
    assert_eq!(&gif[..6], b"GIF89a");
    assert_eq!(&gif[6..10], [0x2C, 0x01, 2, 0]);
    assert_eq!(gif.last(), Some(&0x3B));
    let parsed = parse(&gif);
    assert_eq!((parsed.width, parsed.height), (300, 2));
    assert!(parsed.trailer_last);
}

#[test]
fn the_loop_block_appears_once_before_the_first_frame() {
    let frames = [solid(2, 2, grey(1)), solid(2, 2, grey(2))];
    let bytes = encode_gif(&frames, 10);
    let block = b"\x21\xFF\x0BNETSCAPE2.0\x03\x01\x00\x00\x00";
    let hits = bytes.windows(block.len()).filter(|w| *w == block).count();
    assert_eq!(hits, 1);
    let gif = parse(&bytes);
    assert_eq!(gif.loops, 1);
    assert!(gif.loop_at.unwrap() < gif.first_gce_at.unwrap());
}

#[test]
fn each_frame_has_one_control_block_with_the_delay_asked_for() {
    let frames = [grey(1), grey(2), grey(3)].map(|c| solid(4, 3, c));
    for (fps, cs) in [(10, 10), (3, 33)] {
        let gif = parse(&encode_gif(&frames, delay_cs(fps)));
        assert_eq!(gif.delays, [cs; 3]);
        assert_eq!(gif.frames.len(), 3);
        for (frame, want) in gif.frames.iter().zip(&frames) {
            assert_eq!((frame.width, frame.height), (4, 3));
            assert_eq!(frame.colours(&gif), want.px);
        }
    }
}

#[test]
fn small_frames_round_trip_to_the_exact_colours() {
    let one = solid(1, 1, Rgb::new(1, 2, 3));
    let two = RgbFrame {
        width: 16,
        height: 16,
        px: (0..256)
            .map(|i| {
                if (i / 16 + i % 16) % 2 == 0 {
                    grey(0)
                } else {
                    Rgb::new(250, 10, 20)
                }
            })
            .collect(),
    };
    for frame in [one, two] {
        let gif = parse(&encode_gif(std::slice::from_ref(&frame), 5));
        assert!(gif.global.is_some());
        assert_eq!(gif.frames[0].indices.len(), frame.px.len());
        assert_eq!(gif.frames[0].colours(&gif), frame.px);
    }
}

/// A smooth dark gradient like the sea and aurora art: 320x200, RGB (0..40, 10..60, 30..90).
pub(super) fn dark_gradient() -> RgbFrame {
    let px = (0..200_u16)
        .flat_map(|y| (0..320_u16).map(move |x| (x, y)))
        .map(|(x, y)| (x * 40 / 319, 10 + y * 50 / 199, 30 + (x + y) * 60 / 517))
        .map(|(r, g, b)| {
            Rgb::new(
                r.try_into().unwrap(),
                g.try_into().unwrap(),
                b.try_into().unwrap(),
            )
        })
        .collect();
    RgbFrame {
        width: 320,
        height: 200,
        px,
    }
}

/// The worst channel's mean absolute error and the largest single channel error.
pub(super) fn errors(got: &[Rgb], want: &[Rgb]) -> (f64, u8) {
    assert_eq!(got.len(), want.len());
    let diffs = |pick: fn(Rgb) -> u8| -> Vec<u8> {
        got.iter()
            .zip(want)
            .map(|(g, w)| pick(*g).abs_diff(pick(*w)))
            .collect()
    };
    let per: Vec<Vec<u8>> = vec![diffs(|c| c.r), diffs(|c| c.g), diffs(|c| c.b)];
    let mean = |d: &Vec<u8>| d.iter().map(|&e| f64::from(e)).sum::<f64>() / d.len() as f64;
    let worst_mean = per.iter().map(mean).fold(0.0, f64::max);
    let max = per.iter().flatten().copied().max().unwrap_or(0);
    (worst_mean, max)
}

/// What the fixed 3-3-2 table makes of `c`, for comparison.
fn via_332(c: Rgb) -> Rgb {
    let spread3 = |v: u8| (v >> 5) * 36 + (v >> 5) / 2;
    Rgb::new(spread3(c.r), spread3(c.g), (c.b >> 6) * 85)
}

#[test]
fn a_dark_gradient_of_more_than_256_colours_keeps_within_the_error_bound() {
    let frame = dark_gradient();
    let mut distinct = frame.px.clone();
    distinct.sort_unstable_by_key(|c| (c.r, c.g, c.b));
    distinct.dedup();
    assert!(distinct.len() > 256, "{} colours", distinct.len());
    let gif = parse(&encode_gif(std::slice::from_ref(&frame), 5));
    let (mean, max) = errors(&gif.frames[0].colours(&gif), &frame.px);
    assert!(mean <= 3.0 && max <= 12, "mean {mean}, max {max}");
    let fixed: Vec<Rgb> = frame.px.iter().map(|c| via_332(*c)).collect();
    let (mean_332, max_332) = errors(&fixed, &frame.px);
    assert!(mean_332 > 3.0 && mean_332 > mean, "3-3-2 mean {mean_332}");
    assert!(max_332 > 12 && max_332 > max, "3-3-2 max {max_332}");
}

#[test]
fn gradient_frames_over_256_colours_share_one_adaptive_table() {
    let first = dark_gradient();
    let mut second = dark_gradient();
    for c in &mut second.px {
        *c = Rgb::new(c.r + 2, c.g + 1, c.b + 3);
    }
    let frames = [first, second];
    let gif = parse(&encode_gif(&frames, 5));
    assert_eq!(gif.global.as_ref().map(Vec::len), Some(256));
    for (image, frame) in gif.frames.iter().zip(&frames) {
        assert!(image.local.is_none(), "no flicker from a table per frame");
        let (mean, max) = errors(&image.colours(&gif), &frame.px);
        assert!(mean <= 3.0 && max <= 12, "mean {mean}, max {max}");
    }
}

#[test]
fn colour_sets_of_256_share_one_global_table_and_257_get_local_tables() {
    let first = RgbFrame {
        width: 200,
        height: 1,
        px: (0..200_u8).map(grey).collect(),
    };
    let second_256 = RgbFrame {
        width: 200,
        height: 1,
        px: (0..200_u8).map(|i| grey(i.saturating_add(56))).collect(),
    };
    let gif = parse(&encode_gif(&[first.clone(), second_256.clone()], 5));
    assert_eq!(gif.global.as_ref().map(Vec::len), Some(256));
    assert!(gif.frames.iter().all(|f| f.local.is_none()));
    assert_eq!(gif.frames[1].colours(&gif), second_256.px);

    let mut second_257 = second_256;
    second_257.px[0] = Rgb::new(1, 0, 0);
    let frames = [first, second_257];
    let gif = parse(&encode_gif(&frames, 5));
    assert!(gif.global.is_none());
    for (image, frame) in gif.frames.iter().zip(&frames) {
        assert!(image.local.is_some());
        assert_eq!(
            image.colours(&gif),
            frame.px,
            "exact when the frame alone fits"
        );
    }
}

#[test]
fn no_frames_give_an_empty_looping_file() {
    let gif = parse(&encode_gif(&[], 5));
    assert_eq!((gif.width, gif.height, gif.frames.len()), (0, 0, 0));
    assert!(gif.trailer_last);
}

fn entry(name: &'static str, title: &'static str, check: &'static [&'static str]) -> Entry {
    Entry {
        name,
        title,
        what_it_shows: "What it shows.",
        check,
        fps: 10,
        scale: 1,
        frames: Vec::new,
    }
}

#[test]
fn readme_lists_every_entry_in_order_with_its_link_text_and_checks() {
    let entries = [
        entry("first-one", "First one", &["a holds", "b holds"]),
        entry("second", "Second Thing 2", &["c holds"]),
    ];
    let page = readme(&entries);
    let want = "# ccworld gallery\n\nWritten by `make gallery`; do not edit.\n\n\
        - [First one](#first-one)\n- [Second Thing 2](#second-thing-2)\n\
        \n## First one\n\n![First one](first-one.gif)\n\nWhat it shows.\n\nCheck that:\n\n\
        - a holds\n- b holds\n\
        \n## Second Thing 2\n\n![Second Thing 2](second.gif)\n\nWhat it shows.\n\n\
        Check that:\n\n- c holds\n";
    assert_eq!(page, want);
}

#[test]
fn anchors_drop_punctuation_and_keep_hyphens() {
    let page = readme(&[entry("x", "Beam, lamp_ok & HUD-2", &[])]);
    assert!(page.contains("(#beam-lamp_ok--hud-2)"), "{page}");
}

/// Three frames, 2 x 2, each a different grey.
fn tiny_frames() -> Vec<RgbFrame> {
    (1..=3_u8)
        .map(|i| RgbFrame {
            width: 2,
            height: 2,
            px: vec![Rgb::new(i * 40, 0, 9); 4],
        })
        .collect()
}

fn tiny_entry(name: &'static str, fps: u16, scale: u16) -> Entry {
    Entry {
        fps,
        scale,
        frames: tiny_frames,
        ..entry(name, "Tiny", &["a", "b", "c"])
    }
}

#[test]
fn write_entries_writes_a_gif_per_entry_and_the_page_the_same_every_time() {
    let dir = TempDir::new("gallery");
    let out = dir.path().join("gallery");
    let entries = [tiny_entry("one", 10, 1), tiny_entry("two", 5, 3)];
    write_entries(&out, &entries).unwrap();
    let read = |name: &str| fs::read(out.join(name)).unwrap();
    let first: Vec<Vec<u8>> = ["one.gif", "two.gif"].iter().map(|n| read(n)).collect();
    let page = read("README.md");
    assert_eq!(page, readme(&entries).into_bytes());
    for ((gif, e), side) in first.iter().zip(&entries).zip([2, 6]) {
        let parsed = parse(gif);
        assert_eq!(parsed.frames.len(), 3, "{}", e.name);
        assert_eq!((parsed.width, parsed.height), (side, side), "{}", e.name);
        assert_eq!(parsed.delays[0], delay_cs(e.fps), "{}", e.name);
    }
    assert_ne!(first[0], first[1], "each entry has its own file");
    write_entries(&out, &entries).unwrap();
    assert_eq!(read("one.gif"), first[0]);
    assert_eq!(read("two.gif"), first[1]);
    assert_eq!(read("README.md"), page);
    assert_eq!(
        fs::read_dir(&out).unwrap().count(),
        3,
        "nothing else written"
    );
}

#[test]
fn every_registered_entry_renders_the_same_frames_and_a_gif_of_them_every_time() {
    for e in registry() {
        let (a, b) = (super::rendered::frames_of(e.name), (e.frames)());
        assert_eq!(a, b.as_slice(), "{}: frames differ between renders", e.name);
        // One frame stands for the entry; the encoder's determinism is tested in gif/tests.rs.
        let first = [upscale(&a[0], e.scale)];
        let gif = encode_gif(&first, delay_cs(e.fps));
        assert_eq!(gif, encode_gif(&first, delay_cs(e.fps)), "{}", e.name);
        let parsed = parse(&gif);
        assert_eq!(parsed.frames.len(), 1, "{}", e.name);
        assert_eq!(parsed.width, a[0].width * e.scale, "{}", e.name);
        assert_eq!(parsed.delays[0], delay_cs(e.fps), "{}", e.name);
    }
}

#[test]
fn run_fails_when_the_first_entry_s_gif_cannot_be_written() {
    let dir = TempDir::new("gallery-run");
    let first = registry()[0].name;
    // A directory where the first GIF belongs makes the write fail right after that entry.
    fs::create_dir_all(dir.path().join(format!("{first}.gif"))).unwrap();
    assert!(run(dir.path()).is_err());
}

#[test]
fn run_fails_when_the_directory_cannot_be_made() {
    let dir = TempDir::new("gallery-file");
    let file = dir.write("file", "x");
    assert!(run(&file.join("sub")).is_err());
}
