//! Tests for the gallery's GIF encoder, read back by an independent decoder written here, and
//! for the page and `run`.

use std::fs;

use super::gif::{lzw, quantise, table_332};
use super::{Entry, Rgb, RgbFrame, delay_cs, encode_gif, readme, registry, run};
use crate::testutil::TempDir;

/// A GIF read back: the screen, its tables and every frame.
#[derive(Debug)]
struct Gif {
    width: u16,
    height: u16,
    global: Option<Vec<Rgb>>,
    loops: usize,
    /// Byte offset of the loop block and of the first graphic control extension.
    loop_at: Option<usize>,
    first_gce_at: Option<usize>,
    delays: Vec<u16>,
    frames: Vec<Image>,
    trailer_last: bool,
}

#[derive(Debug)]
struct Image {
    width: u16,
    height: u16,
    local: Option<Vec<Rgb>>,
    indices: Vec<u8>,
}

impl Image {
    /// The colours this frame shows, through its own table or the global one.
    fn colours(&self, gif: &Gif) -> Vec<Rgb> {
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

fn parse(b: &[u8]) -> Gif {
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
fn decode_lzw(data: &[u8]) -> Vec<u8> {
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
fn noise(n: usize, seed: u32) -> Vec<u8> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (s >> 16).to_le_bytes()[0]
        })
        .collect()
}

fn grey(i: u8) -> Rgb {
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

#[test]
fn a_frame_of_more_than_256_colours_goes_through_the_3_3_2_table() {
    let px: Vec<Rgb> = (0..64_u16 * 64)
        .map(|i| (u8::try_from(i % 64).unwrap(), u8::try_from(i / 64).unwrap()))
        .map(|(x, y)| Rgb::new(x * 4, y * 4, (x + y) * 2))
        .collect();
    let frame = RgbFrame {
        width: 64,
        height: 64,
        px,
    };
    let gif = parse(&encode_gif(std::slice::from_ref(&frame), 5));
    assert!(gif.global.is_none());
    let image = &gif.frames[0];
    assert_eq!(image.local.as_ref(), Some(&table_332()));
    let want: Vec<u8> = frame.px.iter().map(|c| quantise(*c)).collect();
    assert_eq!(image.indices, want);
}

#[test]
fn quantise_keeps_the_top_3_3_2_bits_and_its_table_spans_0_to_255() {
    assert_eq!(quantise(Rgb::new(0xE0, 0, 0)), 0b1110_0000);
    assert_eq!(quantise(Rgb::new(0, 0xE0, 0)), 0b0001_1100);
    assert_eq!(quantise(Rgb::new(0, 0, 0xC0)), 0b0000_0011);
    assert_eq!(quantise(Rgb::new(0x9F, 0x5F, 0x7F)), 0b1000_1001);
    let t = table_332();
    assert_eq!((t.len(), t[0], t[255]), (256, grey(0), grey(255)));
    assert_eq!(t[0b1000_1001], Rgb::new(146, 73, 85));
    for (i, c) in (0..=255_u8).zip(&t) {
        assert_eq!(quantise(*c), i, "table entry {i} quantises back to itself");
    }
}

#[test]
fn a_noise_frame_resets_the_table_and_still_round_trips() {
    let px: Vec<Rgb> = noise(300 * 20, 7).into_iter().map(grey).collect();
    let frame = RgbFrame {
        width: 300,
        height: 20,
        px,
    };
    let gif = parse(&encode_gif(std::slice::from_ref(&frame), 5));
    assert_eq!(gif.frames[0].colours(&gif), frame.px);
    let stream = lzw(&noise(6000, 7));
    let clears = count_clears(&stream);
    assert!(
        clears >= 2,
        "expected a reset after the first clear, saw {clears} clears"
    );
}

/// Clear codes in an LZW stream, counted by decoding it with widths tracked.
fn count_clears(data: &[u8]) -> usize {
    let mut seen = 0;
    let mut width = 9;
    let (mut pos, mut size, mut first) = (0, 258, true);
    loop {
        let code: usize = (0..width).fold(0, |acc, i| {
            acc | usize::from(data[(pos + i) / 8] >> ((pos + i) % 8) & 1) << i
        });
        pos += width;
        match code {
            256 => (seen, width, size, first) = (seen + 1, 9, 258, true),
            257 => return seen,
            _ if first => first = false,
            _ => {
                size += 1;
                if size == 1 << width && width < 12 {
                    width += 1;
                }
            }
        }
    }
}

#[test]
fn lzw_round_trips_every_length_across_the_code_width_steps() {
    let data = noise(1300, 3);
    // Every length up to here ends once with the table just short of, at and past each of
    // the widths 10 and 11, where the last code and the end code are easiest to get wrong.
    for len in 0..=1300 {
        let slice = &data[..len];
        assert_eq!(decode_lzw(&lzw(slice)), slice, "length {len}");
    }
    let runs: Vec<u8> = (0..5000_u16)
        .map(|i| (i / 7 % 5).to_le_bytes()[0])
        .collect();
    assert_eq!(decode_lzw(&lzw(&runs)), runs);
}

#[test]
fn lzw_of_nothing_is_clear_then_end() {
    // 256 and 257 in nine bits each, least significant bit first.
    assert_eq!(lzw(&[]), [0x00, 0x03, 0x02]);
    assert_eq!(decode_lzw(&lzw(&[])), Vec::<u8>::new());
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

#[test]
fn run_writes_a_gif_per_entry_and_the_page_the_same_every_time() {
    let dir = TempDir::new("gallery");
    let out = dir.path().join("gallery");
    run(&out).unwrap();
    let names: Vec<&str> = registry().iter().map(|e| e.name).collect();
    let read = |name: &str| fs::read(out.join(name)).unwrap();
    let first: Vec<Vec<u8>> = names.iter().map(|n| read(&format!("{n}.gif"))).collect();
    let page = read("README.md");
    assert_eq!(page, readme(&registry()).into_bytes());
    for (gif, e) in first.iter().zip(registry()) {
        let parsed = parse(gif);
        let frames = (e.frames)();
        assert_eq!(parsed.frames.len(), frames.len());
        assert_eq!(parsed.width, frames[0].width * e.scale);
        assert_eq!(parsed.delays[0], delay_cs(e.fps));
    }
    run(&out).unwrap();
    for (n, before) in names.iter().zip(&first) {
        assert_eq!(&read(&format!("{n}.gif")), before, "{n}.gif changed");
    }
    assert_eq!(read("README.md"), page);
}

#[test]
fn run_fails_when_the_directory_cannot_be_made() {
    let dir = TempDir::new("gallery-file");
    let file = dir.write("file", "x");
    assert!(run(&file.join("sub")).is_err());
}
