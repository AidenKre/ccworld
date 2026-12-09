//! The goal column: `j` and `k` aim for the column the run began in, so a vertical key is
//! undone by its opposite and a run of them is retraced by the reverse run (docs/decisions/0041).

use super::*;

/// The cell after the keys are pressed one after another on one selection, as the app does.
fn run(h: &Harbour, start: &Cell, keys: &[Dir]) -> Cell {
    let mut s = on(start);
    for &key in keys {
        s.walk(key, &h.ships, None, h.lamp);
    }
    s.get().map(str::to_owned)
}

fn opposite(key: Dir) -> Dir {
    match key {
        Dir::Up => Dir::Down,
        Dir::Down => Dir::Up,
        Dir::Left => Dir::Right,
        Dir::Right => Dir::Left,
    }
}

#[test]
fn k_then_j_and_j_then_k_return_to_the_start_from_every_cell() {
    let mut moved = 0;
    for (n, h) in harbours().iter().enumerate() {
        for from in h.cells() {
            for keys in [[Dir::Up, Dir::Down], [Dir::Down, Dir::Up]] {
                assert_eq!(run(h, &from, &keys), from, "{n}: {keys:?} from {from:?}");
                moved += usize::from(run(h, &from, &keys[..1]) != from);
            }
        }
    }
    assert!(moved > 2_000, "{moved}");
}

#[test]
fn a_run_of_vertical_keys_is_retraced_by_the_reverse_run() {
    let mut rng = Rng::new(11);
    let mut longest = 0;
    for (n, h) in harbours().iter().enumerate() {
        for from in h.cells() {
            let keys: Vec<Dir> = (0..=rng.below(12))
                .map(|_| {
                    if rng.below(2) == 0 {
                        Dir::Up
                    } else {
                        Dir::Down
                    }
                })
                .collect();
            let back: Vec<Dir> = keys.iter().rev().map(|&k| opposite(k)).collect();
            let mut s = on(&from);
            for &key in keys.iter().chain(&back) {
                s.walk(key, &h.ships, None, h.lamp);
            }
            assert_eq!(
                s.get().map(str::to_owned),
                from,
                "{n}: {keys:?} from {from:?}"
            );
            longest = longest.max(keys.len());
        }
    }
    assert!(longest >= 10, "{longest}");
}

#[test]
fn a_full_pier_has_cells_whose_columns_do_not_line_up_and_k_j_still_returns() {
    let scene = Scene::new(1);
    let h = harbour(&scene, (8, 0, 0));
    let mut off = 0;
    for from in h.cells() {
        let up = run(&h, &from, &[Dir::Up]);
        if h.at(&up).0 != h.at(&from).0 {
            off += 1;
            assert_eq!(run(&h, &from, &[Dir::Up, Dir::Down]), from, "{from:?}");
            assert_eq!(run(&h, &from, &[Dir::Down, Dir::Up]), from, "{from:?}");
        }
    }
    assert!(off >= 3, "{off}");
}

#[test]
fn h_and_l_forget_the_goal_so_the_next_vertical_key_goes_by_the_new_position() {
    for (n, h) in harbours().iter().enumerate().take(400) {
        for from in h.cells() {
            for side in [Dir::Left, Dir::Right] {
                let moved = run(h, &from, &[Dir::Up, side]);
                let fresh = h.step(&moved, Dir::Down);
                assert_eq!(
                    run(h, &from, &[Dir::Up, side, Dir::Down]),
                    fresh,
                    "{n}: k {side:?} j from {from:?}"
                );
            }
        }
    }
}
