//! The room dories keep: in all twelve slots, drifting through a whole sway, no two overlap
//! each other or the ship they belong to.

use super::super::effects::ShipFx;
use super::super::fleet_draw::ShipDraw;
use super::super::geo::View;
use super::super::scene::{Scene, SceneInput};
use super::super::ship::{Rig, Sails, ShipLook, hull_len};
use super::{DoryPhase, MAX_DORIES, SWAY_MS, dory_box, drift, spot};

fn ship_of(rig: Rig, mirror: bool, key: u64, view: &View) -> ShipDraw {
    let (x, y) = view.to_world(170 * view.k, 140 * view.k);
    let mut fx = ShipFx::default();
    fx.crew.phases = [DoryPhase::Out; MAX_DORIES];
    ShipDraw {
        look: ShipLook {
            rig,
            sails: Sails::Set,
            ports_lit: 90,
            ports_red: false,
            flag: None,
            masthead: None,
            seed: key,
        },
        x,
        y,
        mirror,
        wake: false,
        cable: false,
        phase: 0,
        key,
        fx,
    }
}

/// Whether two inclusive boxes share a pixel.
fn meet(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 <= b.2 && b.0 <= a.2 && a.1 <= b.3 && b.1 <= a.3
}

#[test]
fn no_two_dories_and_no_dory_and_its_ship_overlap_in_any_slot_at_any_moment() {
    let mut worst = i32::MAX;
    for k in [1, 2] {
        let view = View::new(k);
        for rig in [Rig::Ship, Rig::Brig, Rig::Sloop] {
            for (mirror, key) in [(false, 1), (true, 2), (false, 33), (true, 700)] {
                let draw = ship_of(rig, mirror, key, &view);
                let mut scene = Scene::new(k);
                let (_, drawn) = scene.paint(&SceneInput {
                    t_ms: 0,
                    ships: std::slice::from_ref(&draw),
                    spotlight: None,
                    alarm: false,
                    ice: 0,
                });
                let hull = (drawn[0].x0, drawn[0].top, drawn[0].x1, drawn[0].waterline);
                for ms in (0..SWAY_MS).step_by(800) {
                    let boxes: Vec<_> = (0..MAX_DORIES)
                        .map(|j| {
                            let (ox, oy, _) = spot(key, j, hull_len(rig));
                            let (sway, bob) = drift(j, ms);
                            let at = view.to_screen(draw.x + ox + sway, draw.y + oy + bob);
                            dory_box(&view, at)
                        })
                        .collect();
                    for (i, a) in boxes.iter().enumerate() {
                        assert!(
                            !meet(*a, hull),
                            "k{k} {rig:?} slot {i} t{ms}: {a:?} on {hull:?}"
                        );
                        worst = worst.min(if a.0 > hull.2 {
                            a.0 - hull.2
                        } else {
                            hull.0 - a.2
                        });
                        for (j, b) in boxes.iter().enumerate().skip(i + 1) {
                            assert!(
                                !meet(*a, *b),
                                "k{k} {rig:?} slots {i},{j} t{ms}: {a:?} {b:?}"
                            );
                        }
                    }
                }
            }
        }
    }
    // The nearest a dory comes to a hull is more than a pixel, bow and sail included.
    assert!(worst > 1, "{worst}");
}
