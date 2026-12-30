//! Frame-by-frame checks of every gallery entry: every pixel of every tick is pinned in
//! `tests/data/anim/<name>.txt`, and the frames must move, hold, close and stay free of
//! flicker the way the entry promises.
//!
//! Must not know: how an entry draws. It sees only the frames an entry returns.

use std::fmt::Write as _;
use std::fs;
use std::ops::Range;
use std::path::PathBuf;

use super::{
    Rgb, RgbFrame, fleet_draw, frost, ice, labels, layout, registry, route, scene, sweep, things,
};
use crate::world::fleet_draw::BOB_RATE;
use crate::world::snowfall::Snow;
use crate::world::sweep::{SWEEP_HOLD_MS, SWEEP_MS};

/// What an entry promises about its ticks.
struct Spec {
    /// The entry's name in the registry.
    name: &'static str,
    /// Some tick shows exactly the picture of the tick before it (a calm or held part).
    held: bool,
    /// The last frame is the first again: the cycle leaves nothing behind.
    closes: bool,
    /// The pin file's text, read when the test is built.
    pinned: &'static str,
}

macro_rules! spec {
    ($name:literal, $held:expr, $closes:expr) => {
        Spec {
            name: $name,
            held: $held,
            closes: $closes,
            pinned: include_str!(concat!("../../tests/data/anim/", $name, ".txt")),
        }
    };
}

/// One row per registry entry, in page order. A function, not a constant: some flags follow
/// from what an entry's frames are computed from.
fn specs() -> [Spec; 72] {
    [
        spec!("test-pattern", false, false),
        spec!("text-raster", false, false),
        spec!("sea-aurora", false, false),
        spec!("drift-ice", false, false),
        spec!("ship-rigs", false, false),
        spec!("ship-gunports", true, false),
        spec!("labels-overlap", labels::LIMIT_FRAMES > 1, false),
        spec!("selection-clearance", labels::SELECTION_HOLD > 1, false),
        spec!("lighthouse-lamp", things::CALM_FRAMES > 1, false),
        spec!("lighthouse-press", false, false),
        spec!("lighthouse-keeper", false, false),
        spec!("layout-slots", layout::HOLD > 1, true),
        spec!("sea-routes", route::HOLD > 1, false),
        spec!("hud-events", false, false),
        spec!("panel-rename", false, false),
        spec!("settings-screen", false, true),
        spec!("tokens-table", false, true),
        spec!("tokens-empty", false, true),
        spec!("tokens-reading", false, true),
        spec!("tokens-hours", false, true),
        spec!("watch", false, true),
        spec!("clock-12-24", false, true),
        spec!("tokens-hours-12", false, true),
        spec!("reset-countdown", false, false),
        spec!("ship-motion", true, true),
        spec!("spotlight-beam", fleet_draw::BEAM_FRAMES[0] > 1, false),
        spec!("snowfall", false, false),
        spec!("drifting-snow", false, false),
        spec!("flare-fire", true, true),
        spec!("ship-voyage", false, false),
        spec!("startup-sail-in", false, false),
        spec!("sail-off", false, false),
        spec!("gap-fills", false, false),
        spec!("home-waters", false, false),
        spec!("ship-states", true, false),
        spec!("limp-sails", false, false),
        spec!("limp-sails-close", true, true),
        spec!("crossed-nets", false, false),
        spec!("crossed-nets-close", true, true),
        spec!(
            "scene-tick",
            scene::tick_holds(BOB_RATE, Snow::Normal),
            false
        ),
        spec!("scene-alarm", false, false),
        spec!("scene-vs-reference", false, false),
        spec!("frame-states", false, false),
        spec!("frame-selection", false, false),
        spec!("grid-walk", false, false),
        spec!("sea-ice", ice::climb_holds(BOB_RATE, Snow::Normal), false),
        spec!("ice-follows-setting", false, false),
        spec!("ice-climbs-to-full", false, false),
        spec!("ice-full-272x80", false, false),
        spec!("ice-creeps-in", false, false),
        spec!("freeze-over", frost::HOLD > 1, frost::closes(BOB_RATE)),
        spec!("cold-freeze", false, false),
        spec!("cold-freeze-close", false, false),
        spec!(
            "compaction-sweep",
            (sweep::FRAMES - 3) * sweep::FRAME_MS >= SWEEP_MS + SWEEP_HOLD_MS,
            false
        ),
        spec!("dories-at-berths", false, false),
        spec!("dories", false, false),
        spec!("owl-trip", false, false),
        spec!("owls-three", false, false),
        spec!("owls-six", false, false),
        spec!("owl-sheet", false, false),
        spec!("wharfman-errand", false, false),
        spec!("wharfmen-four", false, false),
        spec!("frost-fair", false, false),
        spec!("frost-fair-204x60", false, false),
        spec!("catch-levels", false, false),
        spec!("dock-berths", false, false),
        spec!("ship-pictures", false, false),
        spec!("harbour-everything", false, false),
        spec!("window-137x43", false, false),
        spec!("window-272x80", false, false),
        spec!("resize-snap", false, false),
        spec!("window-sizes", false, false),
    ]
}

/// FNV-1a 64 over the red, green and blue of each pixel, in the order given.
fn hash<'a>(pixels: impl Iterator<Item = &'a Rgb>) -> u64 {
    pixels
        .flat_map(|p| [p.r, p.g, p.b])
        .fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
}

/// Where an entry's pins live.
fn pin_path(name: &str) -> PathBuf {
    let dir = env!("CARGO_MANIFEST_DIR");
    PathBuf::from(dir).join(format!("tests/data/anim/{name}.txt"))
}

/// The tiles a picture is cut into, across and down.
const TILES: (usize, usize) = (8, 5);

/// The most spans a story's ticks are cut into, so the most hashes on a tile's line.
const SPANS: usize = 8;

/// The pixels, or ticks, of part `i` when `len` is cut into `parts`. The parts cover all of
/// `len` with no overlap, whatever the remainder.
fn part(i: usize, parts: usize, len: usize) -> Range<usize> {
    i * len / parts..(i + 1) * len / parts
}

/// The pin text for `frames`: their size and count, then one line per tile holding one hash for
/// each span of ticks. It is by place so that changes to different parts of a picture touch
/// different lines, and the blank line between tiles lets git merge two neighbouring ones.
fn pin_text(frames: &[RgbFrame]) -> String {
    let (w, h) = frames
        .first()
        .map_or((0, 0), |f| (usize::from(f.width), usize::from(f.height)));
    let spans = frames.len().min(SPANS);
    let mut out = format!("size {w}x{h} ticks {}\n", frames.len());
    for ty in 0..TILES.1 {
        for tx in 0..TILES.0 {
            // Writing into a String cannot fail.
            write!(out, "\ntile {tx},{ty}").ok();
            for k in 0..spans {
                let pixels = frames[part(k, spans, frames.len())].iter().flat_map(|f| {
                    part(ty, TILES.1, h).flat_map(move |y| &f.px[y * w..][part(tx, TILES.0, w)])
                });
                write!(out, " {:016x}", hash(pixels)).ok();
            }
            out.push('\n');
        }
    }
    out
}

/// Whether the build's `CCWORLD_REPIN` value asks for the pins to be rewritten. Only the exact
/// value "1" does: a variable left exported as "0" or empty must not turn every build into a
/// rewrite that compares nothing.
fn should_rewrite(repin: Option<&str>) -> bool {
    repin == Some("1")
}

/// Compares the frames with the pin file, or rewrites it when `CCWORLD_REPIN=1` was set at
/// build time (a deliberate act, never the default). A rewrite is an error too, so a re-pin
/// run never counts as a pass.
fn check_pin(name: &str, pinned: &str, frames: &[RgbFrame]) -> Result<(), String> {
    let path = pin_path(name);
    let got = pin_text(frames);
    // Read when the test is built, so a re-pin is a rebuild that nobody does by accident.
    if should_rewrite(option_env!("CCWORLD_REPIN")) {
        let dir = path.parent().ok_or("no pin dir")?;
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        fs::write(&path, got).map_err(|e| e.to_string())?;
        return Err(format!(
            "pins rewritten for {name}; rebuild without CCWORLD_REPIN to check them"
        ));
    }
    if let Some(f) = frames
        .iter()
        .find(|f| (f.width, f.height) != (frames[0].width, frames[0].height))
    {
        return Err(format!("{name}: a frame is {}x{}", f.width, f.height));
    }
    if pinned == got {
        return Ok(());
    }
    Err(format!(
        "{name}: {}; re-pin deliberately with CCWORLD_REPIN=1 cargo test -p ccworld --lib \
         gallery::pins",
        difference(pinned, &got, frames)
    ))
}

/// Says where and when two pin texts differ: every tile and span of ticks, earliest first.
fn difference(pinned: &str, got: &str, frames: &[RgbFrame]) -> String {
    let (mut old, mut new) = (pinned.lines(), got.lines());
    let (was, is) = (old.next().unwrap_or(""), new.next().unwrap_or(""));
    if was != is {
        return format!("pinned `{was}`, got `{is}`");
    }
    let width = usize::from(frames[0].width);
    let height = usize::from(frames[0].height);
    let spans = frames.len().min(SPANS);
    let mut places = Vec::new();
    for (ty, tx) in (0..TILES.1).flat_map(|ty| (0..TILES.0).map(move |tx| (ty, tx))) {
        // Each tile's line follows a blank one.
        let was: Vec<&str> = old.nth(1).unwrap_or("").split(' ').collect();
        let is: Vec<&str> = new.nth(1).unwrap_or("").split(' ').collect();
        for k in 0..spans {
            if was.get(k + 2) != is.get(k + 2) {
                places.push((k, ty, tx));
            }
        }
    }
    if places.is_empty() {
        return "the pin file is not laid out as a re-pin writes it".to_owned();
    }
    places.sort_unstable();
    let list: Vec<String> = places
        .iter()
        .map(|&(k, ty, tx)| {
            let (t, x, y) = (
                part(k, spans, frames.len()),
                part(tx, TILES.0, width),
                part(ty, TILES.1, height),
            );
            format!(
                "tile {tx},{ty} (x {}..{}, y {}..{}) in ticks {}..{}",
                x.start, x.end, y.start, y.end, t.start, t.end
            )
        })
        .collect();
    format!("differs at {}", list.join("; "))
}

/// The number of pixels that differ between two frames.
fn changed(a: &RgbFrame, b: &RgbFrame) -> usize {
    a.px.iter().zip(&b.px).filter(|(x, y)| x != y).count()
}

/// The most pixels that may flip away and back within one tick: one in twenty. Ambient glints
/// do this on a few pixels; a frame that flickers would do it to many more.
fn flicker_budget(f: &RgbFrame) -> usize {
    f.px.len() / 20
}

/// The checks every entry meets, then its own promises.
fn check(name: &str) {
    let entry = registry().into_iter().find(|e| e.name == name).unwrap();
    let spec = specs().into_iter().find(|s| s.name == name).unwrap();
    let frames = (entry.frames)();
    assert!(!frames.is_empty(), "{name}: no frames");
    let size = (frames[0].width, frames[0].height);
    for (tick, f) in frames.iter().enumerate() {
        assert_eq!(
            (f.width, f.height),
            size,
            "{name}: tick {tick} changes size"
        );
        let first = f.px[0];
        assert!(
            f.px.iter().any(|p| *p != first),
            "{name}: tick {tick} is blank"
        );
    }
    check_pin(name, spec.pinned, &frames).unwrap();
    for (tick, w) in frames.windows(3).enumerate() {
        let back = w[0]
            .px
            .iter()
            .zip(&w[1].px)
            .zip(&w[2].px)
            .filter(|((a, b), c)| a != b && a == c)
            .count();
        assert!(
            back <= flicker_budget(&w[0]),
            "{name}: tick {} flickers",
            tick + 1
        );
    }
    let steps: Vec<usize> = frames.windows(2).map(|w| changed(&w[0], &w[1])).collect();
    assert_eq!(
        steps.contains(&0),
        spec.held,
        "{name}: a held tick is {} (ticks that change nothing: {:?})",
        if spec.held {
            "expected"
        } else {
            "not expected"
        },
        steps
            .iter()
            .enumerate()
            .filter(|(_, c)| **c == 0)
            .map(|(i, _)| i + 1)
            .collect::<Vec<_>>()
    );
    assert!(
        frames.len() == 1 || steps.iter().any(|&c| c > 0),
        "{name}: never moves"
    );
    assert_eq!(
        frames.first() == frames.last() && frames.len() > 1,
        spec.closes,
        "{name}: closing"
    );
}

macro_rules! entry_tests {
    ($($test:ident: $name:literal,)*) => {
        $(#[test]
        fn $test() {
            check($name);
        })*
    };
}

entry_tests! {
    test_pattern: "test-pattern",
    text_raster: "text-raster",
    sea_aurora: "sea-aurora",
    drift_ice: "drift-ice",
    ship_rigs: "ship-rigs",
    ship_gunports: "ship-gunports",
    labels_overlap: "labels-overlap",
    selection_clearance: "selection-clearance",
    lighthouse_lamp: "lighthouse-lamp",
    lighthouse_press: "lighthouse-press",
    lighthouse_keeper: "lighthouse-keeper",
    layout_slots: "layout-slots",
    sea_routes: "sea-routes",
    hud_events: "hud-events",
    panel_rename: "panel-rename",
    settings_screen: "settings-screen",
    tokens_table: "tokens-table",
    tokens_empty: "tokens-empty",
    tokens_reading: "tokens-reading",
    tokens_hours: "tokens-hours",
    watch: "watch",
    clock_12_24: "clock-12-24",
    tokens_hours_12: "tokens-hours-12",
    reset_countdown: "reset-countdown",
    ship_motion: "ship-motion",
    spotlight_beam: "spotlight-beam",
    snowfall: "snowfall",
    drifting_snow: "drifting-snow",
    flare_fire: "flare-fire",
    ship_voyage: "ship-voyage",
    startup_sail_in: "startup-sail-in",
    sail_off: "sail-off",
    gap_fills: "gap-fills",
    home_waters: "home-waters",
    ship_states: "ship-states",
    limp_sails: "limp-sails",
    limp_sails_close: "limp-sails-close",
    crossed_nets: "crossed-nets",
    crossed_nets_close: "crossed-nets-close",
    scene_tick: "scene-tick",
    scene_alarm: "scene-alarm",
    scene_vs_reference: "scene-vs-reference",
    frame_states: "frame-states",
    frame_selection: "frame-selection",
    grid_walk: "grid-walk",
    sea_ice: "sea-ice",
    ice_follows_setting: "ice-follows-setting",
    ice_climbs_to_full: "ice-climbs-to-full",
    ice_full_272x80: "ice-full-272x80",
    ice_creeps_in: "ice-creeps-in",
    freeze_over: "freeze-over",
    cold_freeze: "cold-freeze",
    cold_freeze_close: "cold-freeze-close",
    compaction_sweep: "compaction-sweep",
    dories_at_berths: "dories-at-berths",
    dories: "dories",
    owl_trip: "owl-trip",
    owls_three: "owls-three",
    owls_six: "owls-six",
    owl_sheet: "owl-sheet",
    wharfman_errand: "wharfman-errand",
    wharfmen_four: "wharfmen-four",
    frost_fair: "frost-fair",
    frost_fair_204x60: "frost-fair-204x60",
    catch_levels: "catch-levels",
    dock_berths: "dock-berths",
    ship_pictures: "ship-pictures",
    harbour_everything: "harbour-everything",
    window_137x43: "window-137x43",
    window_272x80: "window-272x80",
    resize_snap: "resize-snap",
    window_sizes: "window-sizes",
}

#[test]
fn every_registered_entry_has_a_spec_and_a_test_in_page_order() {
    let names: Vec<&str> = registry().iter().map(|e| e.name).collect();
    let specs: Vec<&str> = specs().iter().map(|s| s.name).collect();
    assert_eq!(names, specs);
}

#[test]
fn the_snow_moves_at_every_tick() {
    let entry = registry()
        .into_iter()
        .find(|e| e.name == "snowfall")
        .unwrap();
    let frames = (entry.frames)();
    for (i, w) in frames.windows(2).enumerate() {
        assert!(w[0] != w[1], "snowfall: tick {} holds still", i + 1);
    }
}

mod places;

#[test]
fn a_pin_that_differs_names_the_entry_and_the_first_tick() {
    let entry = registry()
        .into_iter()
        .find(|e| e.name == "ship-gunports")
        .unwrap();
    let pinned = specs()
        .iter()
        .find(|s| s.name == "ship-gunports")
        .unwrap()
        .pinned;
    let mut frames = (entry.frames)();
    assert!(check_pin("ship-gunports", pinned, &frames).is_ok());
    frames[3].px[0].r ^= 1;
    let err = check_pin("ship-gunports", pinned, &frames).unwrap_err();
    // The first tick of the span that holds tick 3.
    assert!(
        err.starts_with("ship-gunports: differs at tile 0,0 (x 0..7, y 0..8) in ticks 2..4; "),
        "{err}"
    );
    assert!(err.contains("CCWORLD_REPIN=1"), "{err}");
    let mut frames = (entry.frames)();
    frames.pop();
    assert!(
        check_pin("ship-gunports", pinned, &frames)
            .unwrap_err()
            .contains("ticks 16")
    );
}

#[test]
fn only_the_exact_value_one_asks_for_a_rewrite() {
    assert!(!should_rewrite(None));
    assert!(!should_rewrite(Some("0")));
    assert!(!should_rewrite(Some("")));
    assert!(should_rewrite(Some("1")));
}

#[test]
fn the_flicker_budget_is_a_twentieth_of_the_picture() {
    let f = RgbFrame {
        width: 10,
        height: 10,
        px: vec![Rgb::default(); 100],
    };
    assert_eq!(flicker_budget(&f), 5);
    // One tick makes one hash on each tile's line.
    assert_eq!(pin_text(&[f]).lines().nth(2).map(str::len), Some(25));
}
