//! The scene's water map: it is the water of the scene's own view and goes with the scene.

use super::super::super::dory::{DoryPhase, Water};
use super::super::super::fleet_draw::ShipDraw;
use super::super::super::geo::View;
use super::super::Scene;
use super::{input, two_ships};

/// `two_ships` with three dories of each out fishing.
fn crewed(view: &View) -> Vec<ShipDraw> {
    let mut ships = two_ships(view);
    for s in &mut ships {
        s.fx.crew.phases[..3].fill(DoryPhase::Out);
    }
    ships
}

#[test]
fn the_water_map_goes_with_the_scene_and_does_not_grow_with_the_views_seen() {
    let sizes = [(136, 40), (204, 60), (272, 80), (180, 52), (136, 40)];
    let mut first = None;
    for (cols, rows) in sizes {
        let view = View::sized(cols, rows);
        let mut scene = Scene::for_view(view);
        let own = Water::for_view(&view);
        assert_eq!(*scene.water(), own, "{cols}x{rows}");
        let ships = crewed(&view);
        let aboard = two_ships(&view);
        scene.paint(&input(0, &ships));
        assert_ne!(scene.dories().len(), 0, "{cols}x{rows}: the dories are out");
        scene.paint(&input(0, &aboard));
        assert_eq!(scene.dories().len(), 0, "{cols}x{rows}: none aboard");
        assert_eq!(*scene.water(), own, "{cols}x{rows}: drawing keeps the map");
        let (w, h) = (usize::from(cols) * 2, usize::from(rows) * 4);
        assert!(scene.water().bytes() <= (w / 64 + 1) * 8 * h);
        let bytes = scene.water().bytes();
        if (cols, rows) == (136, 40) {
            assert_eq!(
                *first.get_or_insert(bytes),
                bytes,
                "the same after other views"
            );
        }
    }
    assert!(first.is_some());
}
