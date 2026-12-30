//! The gallery: one animated GIF per animation or visual event of ccworld, and one markdown
//! page, `README.md`, that shows them all with a "Check that:" list beside each. `make gallery`
//! writes it to `target/gallery/` for the owner to look at.
//!
//! Development only: compiled for tests and behind the off-by-default `gallery` feature, so the
//! release binary never carries it (docs/decisions/0009). A visual task adds
//! `gallery/<module>.rs` with `pub(crate) fn entries() -> Vec<Entry>`, declares it below and
//! adds one line to `gallery/entries.rs`.
//!
//! Must not know: sessions, Claude's files, the real terminal. Frames come from the entries;
//! the only files touched are the ones `run` writes into the directory it is given.

mod backdrop;
mod catch;
mod clock;
mod cold;
mod compose;
mod countdown;
mod distress;
mod docks;
mod dory;
mod entries;
mod everything;
mod fair;
mod fleet_draw;
mod font;
mod frost;
mod gif;
mod grid_walk;
#[cfg(test)]
mod holds;
mod hud;
mod ice;
mod ice_creep;
mod ice_full;
mod labels;
mod layout;
mod lighthouse;
mod limp;
mod motion_sheets;
mod nets;
mod owl;
mod pictures;
#[cfg(test)]
mod pins;
mod raster;
mod readme;
#[cfg(test)]
mod rendered;
mod resize;
mod route;
mod samples;
mod scene;
mod scene_reference;
mod scene_table;
mod settings;
mod sheet_lookup;
mod sheet_sources;
mod sheets;
mod ship_looks;
mod ship_sprite;
mod sizes;
mod snow;
mod sweep;
#[cfg(test)]
mod tests;
mod things;
mod tokens;
mod voyage;
mod watch;
mod wharfman;

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

pub use ccworld_term::Rgb;
pub use entries::registry;
pub use gif::encode_gif;
pub use raster::raster;
pub use readme::run_readme;
pub use sheets::run_sheets;

/// One picture of an animation: `width` x `height` pixels, row by row from the top, so
/// `px.len() == width * height`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbFrame {
    /// Width in pixels.
    pub width: u16,
    /// Height in pixels.
    pub height: u16,
    /// The pixels, row-major.
    pub px: Vec<Rgb>,
}

/// One animation or visual event in the gallery.
pub struct Entry {
    /// The file stem of its GIF: unique, `[a-z0-9-]+`.
    pub name: &'static str,
    /// The heading on the page. Letters, digits, single spaces and hyphens only, so every
    /// markdown previewer derives the same anchor from it.
    pub title: &'static str,
    /// One or two sentences on what the animation shows.
    pub what_it_shows: &'static str,
    /// Three to six things the owner checks by eye.
    pub check: &'static [&'static str],
    /// Frames per second, 1 to 50.
    pub fps: u16,
    /// Each pixel becomes a `scale` x `scale` block (nearest neighbour), at least 1.
    pub scale: u16,
    /// Every frame of the whole cycle or event, all the same size.
    pub frames: fn() -> Vec<RgbFrame>,
}

/// The GIF delay for `fps` frames per second, in hundredths of a second, rounded to nearest.
/// An `fps` of 0 is taken as 1.
pub(super) fn delay_cs(fps: u16) -> u16 {
    let fps = fps.max(1);
    (100 + fps / 2) / fps
}

/// `frame` with each pixel blown up to a `scale` x `scale` block; a `scale` of 0 is taken as 1.
pub(super) fn upscale(frame: &RgbFrame, scale: u16) -> RgbFrame {
    let k = scale.max(1);
    let width = frame.width.saturating_mul(k);
    let height = frame.height.saturating_mul(k);
    let src_w = usize::from(frame.width);
    let k = usize::from(k);
    let mut px = Vec::with_capacity(usize::from(width) * usize::from(height));
    for y in 0..usize::from(height) {
        for x in 0..usize::from(width) {
            let at = (y / k) * src_w + x / k;
            px.push(frame.px.get(at).copied().unwrap_or_default());
        }
    }
    RgbFrame { width, height, px }
}

/// The markdown anchor of a heading: lower case, spaces as hyphens, other punctuation dropped.
fn anchor(title: &str) -> String {
    title
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_ascii_alphanumeric() || c == '-' || c == '_' => Some(c.to_ascii_lowercase()),
            _ => None,
        })
        .collect()
}

/// The gallery page: a title, a table of contents, then per entry, in order, its heading,
/// its GIF (linked relative to the page, as `<name>.gif`), what it shows and its check list.
pub fn readme(entries: &[Entry]) -> String {
    let mut out = String::from("# ccworld gallery\n\nWritten by `make gallery`; do not edit.\n\n");
    // Writing into a String cannot fail, so the `fmt::Result`s below carry nothing.
    for e in entries {
        writeln!(out, "- [{}](#{})", e.title, anchor(e.title)).ok();
    }
    for e in entries {
        let (title, name, what) = (e.title, e.name, e.what_it_shows);
        write!(
            out,
            "\n## {title}\n\n![{title}]({name}.gif)\n\n{what}\n\nCheck that:\n\n"
        )
        .ok();
        for line in e.check {
            writeln!(out, "- {line}").ok();
        }
    }
    out
}

/// Writes `<name>.gif` for every registered entry and `README.md` into `out_dir`, creating the
/// directory if needed. The same build writes byte-identical files every time.
pub fn run(out_dir: &Path) -> io::Result<()> {
    write_entries(out_dir, &registry())
}

/// `run` for any list of entries, so a test can use a small one.
fn write_entries(out_dir: &Path, entries: &[Entry]) -> io::Result<()> {
    fs::create_dir_all(out_dir)?;
    for e in entries {
        fs::write(out_dir.join(format!("{}.gif", e.name)), entry_gif(e))?;
    }
    fs::write(out_dir.join("README.md"), readme(entries))
}

/// The bytes of `e`'s GIF: its frames blown up by its scale, at its frame rate.
fn entry_gif(e: &Entry) -> Vec<u8> {
    let frames: Vec<RgbFrame> = (e.frames)().iter().map(|f| upscale(f, e.scale)).collect();
    encode_gif(&frames, delay_cs(e.fps))
}

#[cfg(test)]
mod unit_tests {
    use super::{Rgb, RgbFrame, delay_cs, upscale};

    fn grey(i: u8) -> Rgb {
        Rgb::new(i, i, i)
    }

    #[test]
    fn delay_rounds_to_the_nearest_hundredth_and_treats_zero_fps_as_one() {
        let cases = [
            (1, 100),
            (3, 33),
            (6, 17),
            (7, 14),
            (10, 10),
            (50, 2),
            (0, 100),
        ];
        for (fps, cs) in cases {
            assert_eq!(delay_cs(fps), cs, "fps {fps}");
        }
    }

    #[test]
    fn upscale_repeats_each_pixel_into_a_block() {
        let (a, b, c, d) = (grey(1), grey(2), grey(3), grey(4));
        let frame = RgbFrame {
            width: 2,
            height: 2,
            px: vec![a, b, c, d],
        };
        let big = upscale(&frame, 2);
        assert_eq!((big.width, big.height), (4, 4));
        assert_eq!(big.px, [a, a, b, b, a, a, b, b, c, c, d, d, c, c, d, d]);
        assert_eq!(upscale(&frame, 1), frame);
        assert_eq!(upscale(&frame, 0), frame);
        let wide = RgbFrame {
            width: 3,
            height: 1,
            px: vec![a, b, c],
        };
        assert_eq!(upscale(&wide, 3).px[3..9], [b, b, b, c, c, c]);
    }
}
