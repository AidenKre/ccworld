//! The way back: a run of walk keys is retraced by the opposite keys in reverse order, whatever
//! the columns of the ships it passed (docs/decisions/0095).

use super::*;

/// The cell after the keys are pressed one after another on one selection, as the app does.
fn run(h: &Harbour, start: &Cell, keys: &[Dir]) -> Cell {
    let mut s = on(start);
    for &key in keys {
        s.step_dir(key, &h.ships, None);
    }
    s.get().map(str::to_owned)
}

#[test]
fn k_then_j_and_j_then_k_return_to_the_start_from_every_cell() {
    let mut moved = 0;
    for (n, h) in harbours().iter().enumerate() {
        for from in h.cells() {
            for keys in [[Dir::Up, Dir::Down], [Dir::Down, Dir::Up]] {
                // A key that found nothing that way leaves nothing to go back along.
                if run(h, &from, &keys[..1]) == from {
                    continue;
                }
                moved += 1;
                assert_eq!(run(h, &from, &keys), from, "{n}: {keys:?} from {from:?}");
            }
        }
    }
    assert!(moved > 2_000, "{moved}");
}

#[test]
fn a_run_of_any_keys_is_retraced_by_the_reverse_run() {
    let mut rng = Rng::new(11);
    let mut longest = 0;
    for (n, h) in harbours().iter().enumerate().step_by(3) {
        for from in h.cells() {
            let keys: Vec<Dir> = (0..=rng.below(12))
                .map(|_| DIRS[usize::try_from(rng.below(4)).unwrap_or(0)])
                .collect();
            // Only the keys that moved are retraced: one that found nothing that way left no
            // step to undo.
            let mut s = on(&from);
            let mut moved = Vec::new();
            for &key in &keys {
                let before = s.get().map(str::to_owned);
                s.step_dir(key, &h.ships, None);
                if s.get().map(str::to_owned) != before {
                    moved.push(key);
                }
            }
            for &key in moved.iter().rev() {
                s.step_dir(key.opposite(), &h.ships, None);
            }
            assert_eq!(
                s.get().map(str::to_owned),
                from,
                "{n}: {keys:?} from {from:?}"
            );
            longest = longest.max(moved.len());
        }
    }
    assert!(longest >= 10, "{longest}");
}

#[test]
fn a_full_pier_has_cells_whose_columns_do_not_line_up_and_k_j_still_returns() {
    let h = harbour(&View::new(1), (8, 0, 0));
    let mut off = 0;
    for from in h.cells() {
        let up = run(&h, &from, &[Dir::Up]);
        if up != from && h.at(&up).0 != h.at(&from).0 {
            off += 1;
            assert_eq!(run(&h, &from, &[Dir::Up, Dir::Down]), from, "{from:?}");
            let keys = [Dir::Up, Dir::Left, Dir::Right, Dir::Down];
            let sideways = run(&h, &from, &keys[..2]) != up;
            assert!(!sideways || run(&h, &from, &keys) == from, "{from:?}");
        }
    }
    assert!(off >= 3, "{off}");
}

#[test]
fn a_key_after_a_break_in_the_run_moves_on_from_where_it_stands() {
    for (n, h) in harbours().iter().enumerate().take(400) {
        for from in h.cells() {
            for side in [Dir::Left, Dir::Right] {
                let mut s = on(&from);
                s.step_dir(Dir::Up, &h.ships, None);
                s.step_dir(side, &h.ships, None);
                let moved = s.get().map(str::to_owned);
                s.forget_run();
                s.step_dir(Dir::Down, &h.ships, None);
                let fresh = h.step(&moved, Dir::Down);
                assert_eq!(
                    s.get().map(str::to_owned),
                    fresh,
                    "{n}: k {side:?}, a break, j from {from:?}"
                );
            }
        }
    }
}
