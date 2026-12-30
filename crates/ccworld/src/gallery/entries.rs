//! The gallery's registry: every entry, in the order the page shows them.
//!
//! Must not know: how any entry draws its frames.

use super::{Entry, backdrop, labels, samples, ship_sprite, things};

/// Every gallery entry, in page order. A module with entries adds one `extend` line.
pub fn registry() -> Vec<Entry> {
    let mut all = Vec::new();
    all.extend(samples::entries());
    all.extend(backdrop::entries());
    all.extend(ship_sprite::entries());
    all.extend(labels::entries());
    all.extend(things::entries());
    all.extend(super::lighthouse::entries());
    all.extend(super::layout::entries());
    all.extend(super::route::entries());
    all.extend(super::hud::entries());
    all.extend(super::settings::entries());
    all.extend(super::tokens::entries());
    all.extend(super::watch::entries());
    all.extend(super::clock::entries());
    all.extend(super::countdown::entries());
    all.extend(super::fleet_draw::entries());
    all.extend(super::snow::entries());
    all.extend(super::distress::entries());
    all.extend(super::voyage::entries());
    all.extend(super::ship_looks::entries());
    all.extend(super::limp::entries());
    all.extend(super::nets::entries());
    all.extend(super::scene::entries());
    all.extend(super::scene_reference::entries());
    all.extend(super::compose::entries());
    all.extend(super::grid_walk::entries());
    all.extend(super::ice::entries());
    all.extend(super::ice_full::entries());
    all.extend(super::ice_creep::entries());
    all.extend(super::frost::entries());
    all.extend(super::cold::entries());
    all.extend(super::sweep::entries());
    all.extend(super::dory::entries());
    all.extend(super::owl::entries());
    all.extend(super::wharfman::entries());
    all.extend(super::fair::entries());
    all.extend(super::catch::entries());
    all.extend(super::docks::entries());
    all.extend(super::pictures::entries());
    all.extend(super::everything::entries());
    all.extend(super::resize::entries());
    all.extend(super::sizes::entries());
    all
}

#[cfg(test)]
mod tests {
    use super::registry;
    use crate::gallery::rendered;

    #[test]
    fn the_registry_lists_every_entry_in_page_order() {
        let names: Vec<&str> = registry().iter().map(|e| e.name).collect();
        assert_eq!(
            names,
            [
                "test-pattern",
                "text-raster",
                "sea-aurora",
                "drift-ice",
                "ship-rigs",
                "ship-gunports",
                "labels-overlap",
                "selection-clearance",
                "lighthouse-lamp",
                "lighthouse-press",
                "lighthouse-keeper",
                "layout-slots",
                "sea-routes",
                "hud-events",
                "panel-rename",
                "settings-screen",
                "tokens-table",
                "tokens-empty",
                "tokens-reading",
                "tokens-hours",
                "watch",
                "clock-12-24",
                "tokens-hours-12",
                "reset-countdown",
                "ship-motion",
                "spotlight-beam",
                "snowfall",
                "drifting-snow",
                "flare-fire",
                "ship-voyage",
                "startup-sail-in",
                "sail-off",
                "gap-fills",
                "home-waters",
                "ship-states",
                "limp-sails",
                "limp-sails-close",
                "crossed-nets",
                "crossed-nets-close",
                "scene-tick",
                "scene-alarm",
                "scene-vs-reference",
                "frame-states",
                "frame-selection",
                "grid-walk",
                "sea-ice",
                "ice-follows-setting",
                "ice-climbs-to-full",
                "ice-full-272x80",
                "ice-creeps-in",
                "freeze-over",
                "cold-freeze",
                "cold-freeze-close",
                "compaction-sweep",
                "dories-at-berths",
                "dories",
                "owl-trip",
                "owls-three",
                "owls-six",
                "owl-sheet",
                "wharfman-errand",
                "wharfmen-four",
                "frost-fair",
                "frost-fair-204x60",
                "catch-levels",
                "dock-berths",
                "ship-pictures",
                "harbour-everything",
                "window-137x43",
                "window-272x80",
                "resize-snap",
                "window-sizes",
            ]
        );
    }

    #[test]
    fn every_registered_entry_follows_the_rules() {
        let entries = registry();
        assert!(!entries.is_empty(), "the registry holds entries");
        let mut names: Vec<&str> = entries.iter().map(|e| e.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), entries.len(), "names are unique");
        for e in &entries {
            let n = e.name;
            assert!(!n.is_empty(), "empty name");
            let name_ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
            assert!(n.chars().all(name_ok), "{n}: name is [a-z0-9-]+");
            let title_ok = |c: char| c.is_ascii_alphanumeric() || c == ' ' || c == '-';
            assert!(e.title.chars().all(title_ok), "{n}: title chars");
            assert!(
                !e.title.contains("  ") && e.title.trim() == e.title,
                "{n}: title spaces"
            );
            assert!((3..=6).contains(&e.check.len()), "{n}: 3-6 check lines");
            assert!((1..=50).contains(&e.fps), "{n}: fps 1-50");
            assert!(e.scale >= 1, "{n}: scale");
            let frames = rendered::frames_of(e.name);
            assert!(!frames.is_empty(), "{n}: no frames");
            for f in frames {
                assert_eq!(
                    (f.width, f.height),
                    (frames[0].width, frames[0].height),
                    "{n}"
                );
                assert_eq!(
                    f.px.len(),
                    usize::from(f.width) * usize::from(f.height),
                    "{n}"
                );
            }
        }
    }
}
