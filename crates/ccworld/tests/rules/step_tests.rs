//! Rule 6 and the wall clock stepping forward: the one frame in which the animation catches up
//! with the step (ADR 0014) is left out of the budget, and no other frame is.

use super::flow::{WINDOW, settle_ms};
use super::tests::{TICK_MS, fails, flood, watch};
use super::{Tick, Watch};

/// Plays settled quiet frames, then one tick per `(stepped, flooded)` of `plan`: whether the
/// wall clock stepped forward just before it, and whether its frame floods the screen; then a
/// window of quiet frames. The first verdict that is an error.
fn stepped_run(plan: &[(bool, bool)]) -> Result<(), String> {
    let settle = usize::try_from(settle_ms().div_ceil(TICK_MS)).unwrap();
    let mut w = watch();
    let tick = |w: &mut Watch, writes: &[Vec<u8>]| {
        w.check(&Tick {
            writes,
            known: None,
            event: false,
            sizes: (0, 0, 0, 0, 0),
        })
    };
    for _ in 0..settle {
        tick(&mut w, &[])?;
    }
    let mut ch = 'a';
    for &(stepped, flooded) in plan {
        if stepped {
            w.clock_stepped();
        }
        let mut writes = Vec::new();
        if flooded {
            ch = if ch == 'a' { 'b' } else { 'a' };
            writes.push(flood(ch));
        }
        tick(&mut w, &writes)?;
    }
    for _ in 0..WINDOW {
        tick(&mut w, &[])?;
    }
    Ok(())
}

#[test]
fn rule_6_only_the_frame_of_a_forward_clock_step_is_left_out() {
    // A flood is 480 cells, so the budget of 20 ticks x 720 cells x 15% = 2,160 cells holds four
    // floods (1,920) and fails at five (2,400); ADR 0014 follows a forward step at once.
    let on_steps = [(true, true), (false, false)].repeat(5);
    assert_eq!(stepped_run(&on_steps), Ok(()));
    let no_steps = [(false, true), (false, false)].repeat(5);
    fails(stepped_run(&no_steps), "rule 6: ");
    let a_tick_early = [(true, false), (false, true)].repeat(5);
    fails(stepped_run(&a_tick_early), "rule 6: ");
}
