//! The README's pictures: a few gallery entries re-encoded at a size that fits the budget in
//! `docs/decisions/0013-readme-media-is-committed.md`, written to `docs/media/`.
//!
//! Must not know: how an entry draws its frames, or the words the README puts beside them.

use super::{Entry, Rgb, RgbFrame, delay_cs, encode_gif, registry, upscale};
use std::fs;
use std::io;
use std::path::Path;

/// The manifest's file name in `docs/media/`: what `make readme-media` made, as hashes.
const MANIFEST: &str = "manifest.txt";
/// The most one GIF may take, and the most all of them may take together, in bytes: 1.5 MiB
/// and 8 MiB.
const BUDGET: (usize, usize) = (1536 * 1024, 8 * 1024 * 1024);

/// One README picture: the gallery entry it comes from and the size it is written at.
struct Media {
    /// The file stem under `docs/media/`.
    file: &'static str,
    /// The `name` of the gallery entry whose frames it shows.
    entry: &'static str,
    /// Rows cut from the bottom of each frame, in the entry's pixels, before anything else:
    /// the empty strip under the sea.
    crop: u16,
    /// Whether each 2 x 2 block of pixels is averaged into one, after the crop.
    half: bool,
    /// Only every `every`-th frame is kept, each shown `every` times as long, at least 1.
    every: u16,
    /// Each pixel of what is left becomes a `scale` x `scale` block.
    scale: u16,
}

/// Every picture the README shows, in the order it shows them.
const MEDIA: [Media; 7] = [
    Media {
        file: "hero",
        entry: "harbour-everything",
        crop: 16,
        half: false,
        every: 2,
        scale: 1,
    },
    Media {
        file: "working",
        entry: "catch-levels",
        crop: 0,
        half: false,
        every: 1,
        scale: 2,
    },
    Media {
        file: "blocked",
        entry: "spotlight-beam",
        crop: 0,
        half: false,
        every: 1,
        scale: 2,
    },
    Media {
        file: "done",
        entry: "ship-states",
        crop: 0,
        half: false,
        every: 1,
        scale: 1,
    },
    Media {
        file: "error",
        entry: "flare-fire",
        crop: 0,
        half: false,
        every: 1,
        scale: 2,
    },
    Media {
        file: "plan-limit",
        entry: "scene-alarm",
        crop: 16,
        half: false,
        every: 1,
        scale: 2,
    },
    Media {
        file: "selection",
        entry: "frame-selection",
        crop: 0,
        half: false,
        every: 1,
        scale: 1,
    },
];

/// `frame` without its bottom `crop` rows.
fn cropped(frame: &RgbFrame, crop: u16) -> RgbFrame {
    let height = frame.height.saturating_sub(crop);
    let px = frame
        .px
        .iter()
        .take(usize::from(frame.width) * usize::from(height))
        .copied()
        .collect();
    RgbFrame {
        width: frame.width,
        height,
        px,
    }
}

/// `frame` at half the width and height, each pixel the mean of a 2 x 2 block; an odd last
/// column or row is dropped.
fn halved(frame: &RgbFrame) -> RgbFrame {
    let (width, height) = (frame.width / 2, frame.height / 2);
    let src = usize::from(frame.width);
    let at = |x: usize, y: usize| frame.px.get(y * src + x).copied().unwrap_or_default();
    let mut px = Vec::with_capacity(usize::from(width) * usize::from(height));
    for y in 0..usize::from(height) {
        for x in 0..usize::from(width) {
            let block = [
                at(2 * x, 2 * y),
                at(2 * x + 1, 2 * y),
                at(2 * x, 2 * y + 1),
                at(2 * x + 1, 2 * y + 1),
            ];
            let mean = |f: fn(&Rgb) -> u8| {
                let sum: u32 = block.iter().map(|c| u32::from(f(c))).sum();
                u8::try_from((sum + 2) / 4).unwrap_or(u8::MAX)
            };
            px.push(Rgb::new(mean(|c| c.r), mean(|c| c.g), mean(|c| c.b)));
        }
    }
    RgbFrame { width, height, px }
}

/// The bytes of `media`'s GIF: `frames` cropped, halved if asked, then scaled, at `fps`.
fn encode(media: &Media, fps: u16, frames: &[RgbFrame]) -> Vec<u8> {
    let shape = |f: &RgbFrame| {
        let f = cropped(f, media.crop);
        upscale(&if media.half { halved(&f) } else { f }, media.scale)
    };
    let every = media.every.max(1);
    let shaped: Vec<RgbFrame> = frames
        .iter()
        .step_by(usize::from(every))
        .map(shape)
        .collect();
    encode_gif(&shaped, delay_cs(fps).saturating_mul(every))
}

/// FNV-1a over `bytes`: a hash that never changes between Rust versions, unlike `DefaultHasher`.
fn fnv(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A hash of every pixel of `frames`, so a changed scene shows without encoding a GIF.
fn frames_hash(frames: &[RgbFrame]) -> u64 {
    fnv(frames.iter().flat_map(|f| {
        let size = [f.width.to_le_bytes(), f.height.to_le_bytes()].concat();
        let px: Vec<u8> = f.px.iter().flat_map(|c| [c.r, c.g, c.b]).collect();
        size.into_iter().chain(px)
    }))
}

/// The manifest line of one picture: its file stem, the hash of its GIF's bytes and the hash
/// of the frames it was made from.
fn manifest_line(file: &str, gif: &[u8], frames: &[RgbFrame]) -> String {
    format!(
        "{file} gif={:016x} frames={:016x}\n",
        fnv(gif.iter().copied()),
        frames_hash(frames)
    )
}

/// Why `sizes` (file stem, bytes) break the budget, or `None` when they fit.
fn over_budget(sizes: &[(&str, usize)], (max_gif, max_total): (usize, usize)) -> Option<String> {
    if let Some((file, bytes)) = sizes.iter().find(|(_, b)| *b > max_gif) {
        return Some(format!("{file}.gif is {bytes} bytes, over {max_gif}"));
    }
    let total: usize = sizes.iter().map(|(_, b)| b).sum();
    (total > max_total).then(|| format!("the GIFs total {total} bytes, over {max_total}"))
}

/// Writes `<file>.gif` for every README picture into `out_dir` and fails, after writing, if
/// one GIF or all of them together are over the size budget. The same build writes the same
/// bytes every time.
pub fn run_readme(out_dir: &Path) -> io::Result<()> {
    write_media(out_dir, &MEDIA, &registry(), BUDGET)
}

/// `run_readme` for any pictures and entries, so a test can use small ones.
fn write_media(
    out_dir: &Path,
    media: &[Media],
    entries: &[Entry],
    budget: (usize, usize),
) -> io::Result<()> {
    fs::create_dir_all(out_dir)?;
    let mut sizes = Vec::new();
    let mut manifest = String::new();
    for m in media {
        let entry = entries
            .iter()
            .find(|e| e.name == m.entry)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, m.entry))?;
        let frames = (entry.frames)();
        let gif = encode(m, entry.fps, &frames);
        fs::write(out_dir.join(format!("{}.gif", m.file)), &gif)?;
        manifest.push_str(&manifest_line(m.file, &gif, &frames));
        sizes.push((m.file, gif.len()));
    }
    fs::write(out_dir.join(MANIFEST), manifest)?;
    match over_budget(&sizes, budget) {
        Some(why) => Err(io::Error::other(why)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BUDGET, MANIFEST, MEDIA, Media, cropped, halved, manifest_line, over_budget, registry,
        run_readme, write_media,
    };
    use crate::gallery::{Entry, Rgb, RgbFrame};
    use crate::testutil::TempDir;
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::PathBuf;

    const README: &str = include_str!("../../../../README.md");

    fn media_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/media")
    }

    /// The `<file>.gif` names the README links under `docs/media/`, in order.
    fn linked() -> Vec<&'static str> {
        README
            .split("](docs/media/")
            .skip(1)
            .filter_map(|rest| rest.split(')').next())
            .collect()
    }

    #[test]
    fn every_picture_comes_from_a_registered_entry_with_a_unique_file() {
        let names: BTreeSet<&str> = registry().iter().map(|e| e.name).collect();
        let files: BTreeSet<&str> = MEDIA.iter().map(|m| m.file).collect();
        assert_eq!(files.len(), MEDIA.len(), "file stems are unique");
        for m in &MEDIA {
            assert!(names.contains(m.entry), "{}: no such entry", m.entry);
            assert!(m.scale >= 1, "{}: scale", m.file);
        }
    }

    /// `n` frames of 100 x 100 pixels, each pixel a different colour.
    fn noise(n: u32) -> Vec<RgbFrame> {
        (0..n)
            .map(|i| RgbFrame {
                width: 100,
                height: 100,
                px: (0..10_000_u32)
                    .map(|p| {
                        let v = p.wrapping_mul(2_654_435_761).wrapping_add(i * 977);
                        {
                            let b = v.to_le_bytes();
                            Rgb::new(b[1], b[2], b[3])
                        }
                    })
                    .collect(),
            })
            .collect()
    }

    fn rgb(r: u8, g: u8, b: u8) -> Rgb {
        Rgb::new(r, g, b)
    }

    fn channels(frame: &RgbFrame) -> Vec<(u8, u8, u8)> {
        frame.px.iter().map(|c| (c.r, c.g, c.b)).collect()
    }

    #[test]
    fn halved_rounds_each_channel_of_each_two_by_two_block_to_the_nearest_mean() {
        // Rows are 4 wide; blocks are A B over C D. Each channel's sum differs per block so the
        // +2 rounding, the divisor and every source pixel's position change a result.
        let px = vec![
            rgb(1, 0, 3),
            rgb(2, 0, 3),
            rgb(10, 255, 1),
            rgb(20, 255, 0),
            rgb(3, 0, 3),
            rgb(0, 1, 3),
            rgb(30, 255, 0),
            rgb(41, 255, 0),
            rgb(100, 0, 0),
            rgb(0, 7, 0),
            rgb(255, 1, 9),
            rgb(255, 1, 0),
            rgb(0, 0, 0),
            rgb(0, 0, 6),
            rgb(255, 1, 9),
            rgb(255, 0, 0),
        ];
        let out = halved(&RgbFrame {
            width: 4,
            height: 4,
            px,
        });
        assert_eq!((out.width, out.height), (2, 2));
        assert_eq!(
            channels(&out),
            vec![(2, 0, 3), (25, 255, 0), (25, 2, 2), (255, 1, 5)]
        );
    }

    #[test]
    fn halved_drops_an_odd_last_column_and_row_and_reads_with_the_source_stride() {
        let px = (0..3_u8)
            .flat_map(|y| (0..5_u8).map(move |x| rgb(10 * x + y, 3 * x + 7 * y, 200 + x * y)))
            .collect();
        let out = halved(&RgbFrame {
            width: 5,
            height: 3,
            px,
        });
        assert_eq!((out.width, out.height), (2, 1));
        assert_eq!(channels(&out), vec![(6, 5, 200), (26, 11, 201)]);
    }

    #[test]
    fn cropped_keeps_every_column_and_the_top_rows_and_drops_only_the_bottom() {
        let px: Vec<Rgb> = (0..12_u8).map(|i| rgb(i, 100 + i, 200 + i)).collect();
        let frame = RgbFrame {
            width: 3,
            height: 4,
            px,
        };
        let out = cropped(&frame, 1);
        assert_eq!((out.width, out.height), (3, 3));
        assert_eq!(channels(&out), channels(&frame)[..9].to_vec());
        let same = cropped(&frame, 0);
        assert_eq!((same.width, same.height), (3, 4));
        assert_eq!(channels(&same), channels(&frame));
        let none = cropped(&frame, 9);
        assert_eq!((none.width, none.height), (3, 0));
        assert_eq!(channels(&none), vec![]);
    }

    fn entry(name: &'static str, frames: fn() -> Vec<RgbFrame>) -> Entry {
        Entry {
            name,
            title: "Tiny",
            what_it_shows: "",
            check: &[],
            fps: 10,
            scale: 1,
            frames,
        }
    }

    #[test]
    fn write_media_writes_each_picture_at_its_scale_and_fails_on_a_missing_entry() {
        let dir = TempDir::new("readme-media");
        let entries = [entry("tiny", || noise(2))];
        let one = Media {
            file: "pic",
            entry: "tiny",
            crop: 0,
            half: false,
            every: 1,
            scale: 3,
        };
        write_media(dir.path(), &[one], &entries, BUDGET).unwrap();
        let gif = fs::read(dir.path().join("pic.gif")).unwrap();
        // The logical screen size follows the six-byte signature, little-endian.
        assert_eq!(gif[6..10], [44, 1, 44, 1], "300 x 300");
        let gone = Media {
            file: "x",
            entry: "absent",
            crop: 0,
            half: false,
            every: 1,
            scale: 1,
        };
        let err = write_media(dir.path(), &[gone], &entries, BUDGET).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn write_media_still_writes_the_files_when_one_is_over_the_budget() {
        let dir = TempDir::new("readme-media-big");
        let entries = [entry("noisy", || noise(2))];
        let big = Media {
            file: "big",
            entry: "noisy",
            crop: 0,
            half: false,
            every: 1,
            scale: 1,
        };
        let err = write_media(dir.path(), &[big], &entries, (1000, 1_000_000)).unwrap_err();
        assert!(err.to_string().starts_with("big.gif is "), "{err}");
        assert!(dir.path().join("big.gif").exists());
    }

    #[test]
    fn the_budget_names_the_file_or_the_total_that_is_too_big() {
        let (max_gif, max_total) = BUDGET;
        assert_eq!(over_budget(&[("a", max_gif), ("b", 1)], BUDGET), None);
        let one = over_budget(&[("a", 5), ("big", max_gif + 1)], BUDGET).unwrap();
        assert!(one.starts_with("big.gif"), "{one}");
        let total = over_budget(&[("a", max_total / 6 + 1); 6], BUDGET).unwrap();
        assert!(total.contains("total"), "{total}");
        assert_eq!(over_budget(&[("a", max_total / 6); 6], BUDGET), None);
        // A total of exactly the limit fits.
        assert_eq!(over_budget(&[("a", 10), ("b", 10)], (10, 20)), None);
        assert!(over_budget(&[("a", 10), ("b", 11)], (11, 20)).is_some());
    }

    #[test]
    fn the_readme_links_exactly_the_pictures_that_are_written_and_each_exists_in_budget() {
        let files: Vec<String> = MEDIA.iter().map(|m| format!("{}.gif", m.file)).collect();
        let mut want: Vec<&str> = files.iter().map(String::as_str).collect();
        want.sort_unstable();
        let mut got = linked();
        got.sort_unstable();
        got.dedup();
        assert_eq!(got, want, "README links and MEDIA agree");
        let mut sizes = Vec::new();
        for f in &files {
            let bytes = fs::read(media_dir().join(f)).unwrap_or_else(|e| panic!("{f}: {e}"));
            assert!(bytes.starts_with(b"GIF89a"), "{f}: not a GIF");
            sizes.push((f.as_str(), bytes.len()));
        }
        assert_eq!(over_budget(&sizes, BUDGET), None);
        let on_disk = fs::read_dir(media_dir()).unwrap().count();
        assert_eq!(
            on_disk,
            MEDIA.len() + 1,
            "only the pictures and the manifest"
        );
    }

    #[test]
    fn the_committed_pictures_and_their_frames_match_the_manifest() {
        let manifest = fs::read_to_string(media_dir().join(MANIFEST)).unwrap();
        let entries = registry();
        let mut want = String::new();
        for m in &MEDIA {
            let gif = fs::read(media_dir().join(format!("{}.gif", m.file))).unwrap();
            let entry = entries.iter().find(|e| e.name == m.entry).unwrap();
            want.push_str(&manifest_line(m.file, &gif, &(entry.frames)()));
        }
        assert!(
            manifest == want,
            "docs/media is stale: run `make readme-media`"
        );
    }

    #[test]
    fn run_readme_fails_when_the_directory_cannot_be_made() {
        let dir = TempDir::new("readme-file");
        let file = dir.write("file", "x");
        assert!(run_readme(&file.join("sub")).is_err());
    }

    #[test]
    fn every_image_in_the_readme_has_alt_text() {
        let images: Vec<&str> = README.split("![").skip(1).collect();
        assert!(images.len() >= MEDIA.len(), "every picture is shown");
        for rest in images {
            let alt = rest.split("](").next().unwrap_or("");
            assert!(alt.trim().len() >= 8, "alt text too short: {alt:?}");
        }
    }
}
