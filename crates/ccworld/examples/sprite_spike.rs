//! Spike 302, throwaway: the harbour as cells with N extra dories drawn over it either in the
//! cells or as kitty graphics-protocol images, for looking at and measuring. Run it only in a
//! kitty made for it: `sprite_spike <cells|images> <count>`.
//!
//! Environment: `CELL` (`WxH`, the cell in terminal pixels, needed), `STILL` (tick to stop at),
//! `Z` (the images' z-index, 1), `STATS` (file for bytes written), `FOLLOW` (re-read the size
//! each second and upload again when the cell changes), `SCALE` (let kitty scale with c and r),
//! `KEEP` (leave the images behind on exit).
//!
//! Must not know: real sessions. The fleet is the bench's made-up one.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use ccworld::bench::synthetic_fleet;
use ccworld::prefs::SeaIce;
use ccworld::ui::compose::{ComposeInput, Composer};
use ccworld::ui::text::LocalTime;
use ccworld::world::canvas::Canvas;
use ccworld::world::dory::paint_dory;
use ccworld_term::diff::{diff, diff_cells};
use ccworld_term::{Caps, Frame, Rgb};

/// Fixed "now" of the made-up fleet.
const NOW_MS: u64 = 1_700_000_000_000;
/// The animation time the first tick starts from, so the fleet has sailed in.
const START_TICK: u64 = 60;
/// Box of the picture of a dory round its `paint_dory` point, in picture pixels.
const PAD: i32 = 8;
/// Width and height of that box.
const BOX: (i32, i32) = (13 + 2 * PAD, 11 + 2 * PAD);
/// The image ids: a dory facing left and one facing right.
const IDS: [u32; 2] = [9001, 9002];
const END: &[u8] = b"\x1b[?2026l";

fn env(name: &str) -> Option<i64> {
    std::env::var(name).ok()?.parse().ok()
}

/// Runs `program` on this terminal and returns the two numbers it prints.
fn pair(program: &str, args: &[&str], split: char) -> Option<(i32, i32)> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::inherit())
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let (a, b) = text.trim().split_once(split)?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// The window in cells.
fn cells() -> (u16, u16) {
    let (rows, cols) = pair("/bin/stty", &["size"], ' ').unwrap_or((40, 136));
    (cols.try_into().unwrap_or(136), rows.try_into().unwrap_or(40))
}

/// The cell in terminal pixels.
fn cell_px(cols: u16, rows: u16) -> (i32, i32) {
    if let Ok(cell) = std::env::var("CELL")
        && let Some((w, h)) = cell.split_once('x')
    {
        return (w.parse().unwrap_or(8), h.parse().unwrap_or(16));
    }
    let kitten = "/Applications/kitty.app/Contents/MacOS/kitten";
    let (w, h) = pair(kitten, &["icat", "--print-window-size"], 'x').unwrap_or((1088, 640));
    (w / i32::from(cols), h / i32::from(rows))
}

fn base64(data: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in data.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            let six = usize::try_from(n >> (18 - 6 * i) & 63).unwrap_or(0);
            s.push(if i <= c.len() { char::from(A[six]) } else { '=' });
        }
    }
    s
}

/// A dory on a canvas of one colour.
fn on(colour: Rgb, right: bool, size: i32) -> Canvas {
    let mut c = Canvas::new(BOX.0, BOX.1);
    c.rect((0, 0), (BOX.0 - 1, BOX.1 - 1), colour, 256);
    paint_dory(&mut c, (PAD, PAD + 4), right, size);
    c
}

/// Appends the upload of the dory's picture at exactly the terminal pixels its picture pixels
/// cover: painted over black and over white to learn how much of each pixel is the boat's.
fn upload(out: &mut Vec<u8>, id: u32, right: bool, size: i32, cell: (i32, i32)) {
    let dark = on(Rgb::new(0, 0, 0), right, size);
    let light = on(Rgb::new(255, 255, 255), right, size);
    let (wide, high) = (BOX.0 * cell.0 / 2, BOX.1 * cell.1 / 4);
    let mut rgba = Vec::new();
    for py in 0..high {
        for px in 0..wide {
            let at = (px * 2 / cell.0, py * 4 / cell.1);
            let b = dark.get(at.0, at.1).unwrap_or_default();
            let w = light.get(at.0, at.1).unwrap_or_default();
            let gaps = [(w.r, b.r), (w.g, b.g), (w.b, b.b)];
            let gap = gaps.iter().map(|&(w, b)| i32::from(w) - i32::from(b)).min();
            let gap = gap.unwrap_or(255).clamp(0, 255);
            let alpha = 255 - gap;
            let plain = |v: u8| u8::try_from((i32::from(v) * 255 / alpha.max(1)).min(255)).unwrap_or(255);
            rgba.extend([plain(b.r), plain(b.g), plain(b.b), u8::try_from(alpha).unwrap_or(255)]);
        }
    }
    let data = base64(&rgba);
    let chunks: Vec<&[u8]> = data.as_bytes().chunks(4096).collect();
    for (i, chunk) in chunks.iter().enumerate() {
        let more = u8::from(i + 1 < chunks.len());
        let mut head = String::new();
        if i == 0 {
            write!(head, "a=t,f=32,s={wide},v={high},i={id},q=2,").ok();
        }
        write!(head, "m={more}").ok();
        out.extend(format!("\x1b_G{head};").bytes());
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\x1b\\");
    }
}

/// Where sprite `i` of `n` is at `tick`, as `paint_dory` takes it: every one moves each tick.
fn place(i: i32, n: i32, tick: u64, view: (i32, i32)) -> (i32, i32, bool) {
    let across = (1..).find(|a| a * a >= n * 2).unwrap_or(1);
    let down = (n + across - 1) / across;
    let wave = |period: i64, phase: i64| {
        let t = (i64::try_from(tick).unwrap_or(0) + phase) % (2 * period);
        i32::try_from((t - period).abs()).unwrap_or(0)
    };
    let x = view.0 / 20 + (i % across) * view.0 * 9 / 10 / across + wave(20, i64::from(i) * 7);
    let y = view.1 / 6 + (i / across) * view.1 * 7 / 10 / down + wave(4, i64::from(i)) / 2;
    (x, y, i % 2 == 0)
}

/// Appends the placement of sprite `i`; the same ids move it.
fn put(out: &mut Vec<u8>, i: i32, at: (i32, i32, bool), cell: (i32, i32), z: i64) {
    let px = (at.0 - PAD) * cell.0 / 2;
    let py = (at.1 - PAD - 4) * cell.1 / 4;
    let (col, row) = (px.div_euclid(cell.0), py.div_euclid(cell.1));
    let id = IDS[usize::from(at.2)];
    let how = if env("SCALE").is_some() {
        let (c, r) = ((BOX.0 + 1) / 2, (BOX.1 + 3) / 4);
        format!("c={c},r={r},")
    } else {
        format!("X={},Y={},", px.rem_euclid(cell.0), py.rem_euclid(cell.1))
    };
    out.extend(
        format!(
            "\x1b[{};{}H\x1b_Ga=p,i={id},p={},{how}z={z},C=1,q=2\x1b\\",
            row + 1,
            col + 1,
            i + 1
        )
        .bytes(),
    );
}

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let images = args.first().is_some_and(|a| a == "images");
    let n: i32 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(12);
    let (still, z) = (env("STILL"), env("Z").unwrap_or(1));
    let follow = env("FOLLOW").is_some();
    let stats = std::env::var("STATS").ok();
    let (mut cols, mut rows) = cells();
    let mut cell = cell_px(cols, rows);
    let view = synthetic_fleet(NOW_MS);
    let mut composer = Composer::new();
    let mut held: Option<Frame> = None;
    let mut out = io::stdout().lock();
    out.write_all(b"\x1b[?1049h\x1b[?25l\x1b[H\x1b[2J")?;
    let mut bytes: u64 = 0;
    let mut first = true;
    let started = Instant::now();
    let caps = Caps::default();
    for tick in START_TICK.. {
        let mut buf = Vec::new();
        let due = started + Duration::from_millis((tick - START_TICK) * 200);
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        if follow && tick % 5 == 0 {
            let now = cells();
            let px = cell_px(now.0, now.1);
            if now != (cols, rows) || px != cell {
                (cols, rows) = now;
                first |= px != cell;
                cell = px;
                held = None;
            }
        }
        let now = still.and_then(|s| u64::try_from(s).ok()).map_or(tick, |s| tick.min(s));
        let picture = (i32::from(cols) * 2, i32::from(rows) * 4);
        let at: Vec<(i32, i32, bool)> = (0..n).map(|i| place(i, n, now, picture)).collect();
        if !images {
            composer.sprites = at.iter().map(|&(x, y, r)| (x, y, r)).collect();
        }
        let t_ms = now * 200;
        let input = ComposeInput {
            view: &view,
            selected: None,
            rename: None,
            notices: &[],
            now_ms: NOW_MS + t_ms,
            local: LocalTime::utc(),
            t_ms,
            sea_ice: SeaIce::Auto,
            ice_start: 0,
        };
        let next = composer.compose(&input, cols, rows);
        let start = buf.len();
        diff(held.as_ref(), &next, caps, &mut buf);
        if images {
            if buf.len() > start {
                buf.truncate(buf.len() - END.len());
            } else {
                buf.extend_from_slice(b"\x1b[?2026h");
            }
            // After any clear: erasing the screen frees images that have no placement.
            let size = composer.dory_px().unwrap_or(7);
            if held.is_none() || first {
                upload(&mut buf, IDS[0], false, size, cell);
                upload(&mut buf, IDS[1], true, size, cell);
                first = false;
            }
            for (i, &p) in (0..).zip(&at) {
                put(&mut buf, i, p, cell, z);
            }
            buf.extend_from_slice(END);
        }
        bytes += buf.len() as u64;
        out.write_all(&buf)?;
        out.flush()?;
        let mut frame = next;
        if still.is_none() {
            std::thread::sleep(
                (due + Duration::from_millis(100)).saturating_duration_since(Instant::now()),
            );
            let before = frame.clone();
            if let Some(touched) = composer.snow_frame(t_ms + 100, &mut frame) {
                let mut snow = Vec::new();
                if diff_cells(&before, &frame, &touched, caps, &mut snow).is_none() {
                    diff(Some(&before), &frame, caps, &mut snow);
                }
                bytes += snow.len() as u64;
                out.write_all(&snow)?;
                out.flush()?;
            }
        }
        held = Some(frame);
        if let Some(path) = stats.as_ref().filter(|_| tick % 5 == 0) {
            std::fs::write(path, format!("{} {bytes}\n", tick - START_TICK))?;
        }
        if still.and_then(|s| u64::try_from(s).ok()).is_some_and(|s| tick > s + 3) {
            break;
        }
    }
    std::thread::sleep(Duration::from_secs(env("HOLD").and_then(|h| h.try_into().ok()).unwrap_or(600)));
    if env("KEEP").is_none() {
        for id in IDS {
            write!(out, "\x1b_Ga=d,d=I,i={id},q=2\x1b\\")?;
        }
    }
    out.write_all(b"\x1b[?25h\x1b[?1049l")?;
    out.flush()
}
