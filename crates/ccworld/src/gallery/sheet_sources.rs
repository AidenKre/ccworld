//! Which source functions draw each gallery entry, for the index of the art sheets.
//!
//! Must not know: how a sheet is laid out; this is only a table from entry name to code.

/// The ship sprite builder.
const SHIP: &str = "world/ship.rs:ship_sprite";
/// The fleet painter.
const FLEET: &str = "world/fleet_draw.rs:paint_fleet";
/// The sky and sea painter.
const SKY: &str = "world/backdrop.rs:paint_sky_and_sea";
/// The screen composer.
const COMPOSE: &str = "ui/compose.rs:Composer";
/// The cell rasteriser.
const RASTER: &str = "gallery/raster.rs:raster";

/// The `file:function` places that draw the entry called `name`, gallery driver first and the
/// drawing code of the world after it. An unknown name has none.
pub(super) fn sources(name: &str) -> &'static [&'static str] {
    match name {
        "test-pattern" => &["gallery/samples.rs:test_pattern"],
        "text-raster" => &["gallery/samples.rs:text_raster", RASTER],
        "sea-aurora" => &["gallery/backdrop.rs:sea_aurora", SKY],
        "drift-ice" => &[
            "gallery/backdrop.rs:drift_ice",
            SKY,
            "world/backdrop.rs:paint_skerries",
        ],
        "ship-rigs" => &["gallery/ship_sprite.rs:rigs", SHIP],
        "ship-gunports" => &["gallery/ship_sprite.rs:gunports", SHIP],
        "labels-overlap" => &[
            "gallery/labels.rs:overlap_frames",
            RASTER,
            "ui/labels.rs:place_labels",
        ],
        "selection-clearance" => &[
            "gallery/labels.rs:selection_frames",
            RASTER,
            "ui/marker.rs:Marker::reserve",
        ],
        "lighthouse-lamp" => &[
            "gallery/things.rs:lamp_frames",
            "world/things.rs:paint_things",
            "world/things.rs:paint_lamp",
        ],
        "lighthouse-press" => &[
            "gallery/lighthouse.rs:frames",
            COMPOSE,
            "world/pulse.rs:paint_pulse",
        ],
        "lighthouse-keeper" => &[
            "gallery/lighthouse.rs:keeper_frames",
            COMPOSE,
            "ui/text.rs:keeper_label",
        ],
        "layout-slots" => &["gallery/layout.rs:frames", "world/layout.rs"],
        "window-sizes" => &[
            "gallery/sizes.rs:frames",
            COMPOSE,
            "world/layout.rs",
            "world/motion.rs",
        ],
        "resize-snap" => &[
            "gallery/resize.rs:frames",
            COMPOSE,
            "world/motion.rs",
            "world/route.rs",
        ],
        "sea-routes" => &["gallery/route.rs:frames", "world/route.rs"],
        "hud-events" => &["gallery/hud.rs:event_frames", RASTER, "ui/hud.rs:draw_hud"],
        "panel-rename" => &["gallery/hud.rs:rename_frames", RASTER, "ui/hud.rs:draw_hud"],
        "settings-screen" => &["gallery/settings.rs:frames", RASTER, "ui/settings.rs:draw"],
        "tokens-table" => &["gallery/tokens.rs:table_frames", RASTER, "ui/tokens.rs"],
        "tokens-empty" => &["gallery/tokens.rs:empty_frames", RASTER, "ui/tokens.rs"],
        "tokens-reading" => &["gallery/tokens.rs:reading_frames", RASTER, "ui/tokens.rs"],
        "tokens-hours" => &["gallery/tokens.rs:hours_frames", RASTER, "ui/tokens.rs"],
        "watch" => &["gallery/watch.rs:frames", RASTER, "ui/watch.rs"],
        "clock-12-24" => &["gallery/clock.rs:bar_frames", RASTER, "ui/hud.rs:draw_hud"],
        "tokens-hours-12" => &["gallery/tokens.rs:hours_story", RASTER, "ui/tokens.rs"],
        "reset-countdown" => &[
            "gallery/countdown.rs:frames",
            RASTER,
            "ui/hud/bar.rs:bar_for",
            "ui/countdown.rs:countdown",
        ],
        "ship-motion" => &["gallery/fleet_draw.rs:motion", FLEET, SHIP],
        "spotlight-beam" => &[
            "gallery/fleet_draw.rs:beam",
            "world/spotlight.rs:paint_spotlight",
            FLEET,
        ],
        "snowfall" => &["gallery/fleet_draw.rs:snow", "world/snowfall.rs:Snowfall"],
        "drifting-snow" => &[
            "gallery/snow.rs:panels",
            "world/snowfall.rs:Snowfall",
            "world/snowfall/wind.rs",
        ],
        "flare-fire" => &[
            "gallery/distress.rs:frames",
            "world/distress.rs:paint_flare",
            "world/distress.rs:paint_fire",
            FLEET,
        ],
        "ship-voyage" => &["gallery/voyage.rs:frames", FLEET, "world/motion.rs"],
        "startup-sail-in" => &["gallery/voyage.rs:startup_frames", FLEET, "world/motion.rs"],
        "gap-fills" => &["gallery/voyage.rs:gap_frames", FLEET, "world/layout.rs"],
        "home-waters" => &["gallery/voyage.rs:home_frames", FLEET, "world/layout.rs"],
        "sail-off" => &[
            "gallery/voyage.rs:sail_off_frames",
            FLEET,
            "world/motion.rs",
        ],
        _ => states_and_after(name),
    }
}

/// The entries from `ship-states` on.
fn states_and_after(name: &str) -> &'static [&'static str] {
    match name {
        "ship-states" => &[
            "gallery/ship_looks.rs:frames",
            FLEET,
            SHIP,
            "world/things.rs:paint_lamp",
            "world/spotlight.rs:paint_spotlight",
        ],
        "limp-sails" => &[
            "gallery/limp.rs:harbour",
            "ui/ships/slack.rs:slacken",
            "world/ship/slack.rs:hang",
            "world/ship/slack.rs:foresail",
            "world/ship/slack.rs:mainsail",
            COMPOSE,
        ],
        "limp-sails-close" => &[
            "gallery/limp.rs:close",
            FLEET,
            "world/ship/slack.rs:hang",
            "world/ship/slack.rs:foresail",
            "world/ship/slack.rs:mainsail",
        ],
        "scene-tick" => &["gallery/scene.rs:tick", "world/scene.rs:Scene::paint"],
        "scene-alarm" => &[
            "gallery/scene.rs:alarm",
            "world/scene.rs:Scene::paint",
            "world/things.rs:paint_lamp",
            "world/frost.rs:paint_ice_collar",
        ],
        "scene-vs-reference" => &[
            "gallery/scene_reference.rs:frames",
            "world/scene.rs:Scene::paint",
        ],
        "frame-states" => &["gallery/compose.rs:states", COMPOSE, RASTER],
        "frame-selection" => &["gallery/compose.rs:selection", COMPOSE, RASTER],
        "grid-walk" => &[
            "gallery/grid_walk.rs:walk_frames",
            COMPOSE,
            "ui/select/grid.rs",
        ],
        "sea-ice" => &[
            "gallery/ice.rs:climb_and_thaw",
            "world/ice.rs",
            "world/scene.rs:Scene::paint",
        ],
        "ice-follows-setting" => &["gallery/ice.rs:follows_setting", "world/ice.rs", COMPOSE],
        "ice-climbs-to-full" => &["gallery/ice_full.rs:climb", "world/ice.rs", COMPOSE],
        "ice-creeps-in" => &[
            "gallery/ice_creep.rs:opening",
            "world/ice/creep.rs",
            COMPOSE,
        ],
        "ice-full-272x80" => &["gallery/ice_full.rs:full_wide", "world/ice.rs", COMPOSE],
        "freeze-over" => &[
            "gallery/frost.rs:frames",
            "world/frost.rs:paint_ice_collar",
            FLEET,
        ],
        "cold-freeze" | "cold-freeze-close" => &[
            "gallery/cold.rs:story",
            "world/crystal.rs",
            "ui/cold.rs",
            COMPOSE,
        ],
        "compaction-sweep" => &["gallery/sweep.rs:frames", "world/sweep.rs", FLEET],
        _ => dories_and_after(name),
    }
}

/// How one owl is painted.
const OWL: &str = "world/owl/sprite.rs:paint";

/// The entries from `dories-at-berths` on.
fn dories_and_after(name: &str) -> &'static [&'static str] {
    match name {
        "dories-at-berths" => &[
            "gallery/dory.rs:berth_frames",
            "world/dory.rs:paint_dories",
            "world/dory/plan.rs:plans",
            "world/dory/water.rs:clear",
        ],
        "dories" => &[
            "gallery/dory.rs:frames",
            "world/dory.rs:paint_dory",
            "world/dory.rs:paint_dories",
        ],
        "owl-trip" => &["gallery/owl.rs:trip", "world/owl/flock.rs:Flock::step", OWL],
        "owls-three" => &["gallery/owl.rs:three", "world/owl/track.rs:Site::at", OWL],
        "owls-six" => &[
            "gallery/owl.rs:six",
            "ui/compose/afloat.rs:Composer::sprites",
            OWL,
        ],
        "owl-sheet" => &["gallery/owl.rs:sheet", "world/owl/grids.rs:FLYING", OWL],
        "wharfman-errand" => &[
            "gallery/wharfman.rs:errand",
            "world/wharfman.rs:Wharfmen::walk",
            "world/wharfman/way.rs:CORNERS",
            "world/wharfman/sprite.rs:paint",
        ],
        "wharfmen-four" => &[
            "gallery/wharfman.rs:four",
            "world/wharfman.rs:Wharfmen::lay",
            "world/wharfman/sprite.rs:paint",
        ],
        "wharfman-sheet" => &[
            "gallery/wharfman/sheet.rs:frames",
            "world/wharfman/grids.rs:SIDE",
            "world/wharfman/sprite.rs:paint",
        ],
        "frost-fair" => &[
            "gallery/fair.rs:whole",
            "world/fair.rs:Season::at",
            "world/fair/ways.rs:Ways::round",
            "world/fair/sprite.rs:paint_tent",
            "world/fair/sprite.rs:paint_skater",
        ],
        "frost-fair-204x60" => &[
            "gallery/fair.rs:crowded",
            "world/fair/ground.rs:tents",
            "world/fair/sprite.rs:paint_tent",
        ],
        "catch-levels" => &[
            "gallery/catch.rs:frames",
            "world/catch.rs:paint_catch",
            "world/catch.rs:paint_fish",
            "world/catch.rs:paint_gulls",
        ],
        "dock-berths" => &[
            "gallery/docks.rs:frames",
            "world/layout/docks.rs:CALM",
            "world/layout/docks.rs:PIER",
            "world/layout/queue.rs:Layout::place",
            "ui/labels.rs:place_labels",
        ],
        "ship-pictures" => &[
            "gallery/pictures.rs:frames",
            "world/fleet_draw/pieces.rs:ride",
            "ui/compose/afloat.rs:Composer::sprites",
            "gallery/raster/over.rs:composed",
        ],
        "harbour-everything" => &[
            "gallery/everything.rs:frames",
            "world/scene.rs:Scene::paint",
            "world/shore.rs:paint_snow",
            "world/shore.rs:paint_harbour",
            "world/things.rs:paint_things",
            "world/snowfall.rs:Snowfall",
            COMPOSE,
        ],
        "window-137x43" => &[
            "gallery/everything.rs:frames_137",
            "world/scene.rs:Scene::paint",
            "world/shore.rs:paint_snow",
            "world/shore.rs:paint_harbour",
            "world/things.rs:paint_things",
            "world/snowfall.rs:Snowfall",
            COMPOSE,
        ],
        "window-272x80" => &[
            "gallery/everything.rs:frames_272",
            "world/scene.rs:Scene::paint",
            "world/shore.rs:paint_snow",
            "world/shore.rs:paint_harbour",
            "world/things.rs:paint_things",
            "world/snowfall.rs:Snowfall",
            COMPOSE,
        ],
        _ => &[],
    }
}
