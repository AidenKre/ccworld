//! Cuts a failing list of steps down to the shortest that still breaks the same rule: whole
//! chunks first, then one step at a time, then simpler steps in place of the ones left.
//!
//! Must not know: what a step is or how a run is carried out; it is given a way to ask whether
//! a list still fails.

/// The shortest, simplest list reached from `steps` for which `fails` still says yes, found
/// within `budget` replays. `simplify` gives simpler stand-ins for a step and `rewrites`
/// simpler versions of the whole list (each shorter than the list, or reached once).
pub(crate) fn shrink<S: Clone + PartialEq>(
    mut steps: Vec<S>,
    simplify: impl Fn(&S) -> Vec<S>,
    rewrites: impl Fn(&[S]) -> Vec<Vec<S>>,
    mut fails: impl FnMut(&[S]) -> bool,
    budget: usize,
) -> Vec<S> {
    let mut spent = 0;
    let mut try_it = |list: &[S]| {
        spent += 1;
        spent <= budget && fails(list)
    };
    loop {
        let before = steps.clone();
        let mut chunk = steps.len().div_ceil(2).max(1);
        loop {
            let mut at = 0;
            while at < steps.len() {
                let end = (at + chunk).min(steps.len());
                let mut cut = steps.clone();
                cut.drain(at..end);
                if try_it(&cut) {
                    steps = cut;
                } else {
                    at = end;
                }
            }
            if chunk == 1 {
                break;
            }
            chunk = chunk.div_ceil(2);
        }
        while let Some(better) = rewrites(&steps).into_iter().find(|list| try_it(list)) {
            steps = better;
        }
        for at in 0..steps.len() {
            while let Some(simpler) = simplify(&steps[at]).into_iter().find(|s| {
                let mut list = steps.clone();
                list[at] = s.clone();
                try_it(&list)
            }) {
                steps[at] = simpler;
            }
        }
        if steps == before {
            return steps;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_steps_the_failure_needs() {
        let steps: Vec<u32> = (1..=40).collect();
        let out = shrink(
            steps,
            |_| vec![],
            |_| vec![],
            |l| l.contains(&7) && l.contains(&31),
            1_000,
        );
        assert_eq!(out, [7, 31]);
    }

    #[test]
    fn simplifies_what_is_left() {
        let out = shrink(
            vec![100, 9],
            |n: &u32| if *n > 1 { vec![n / 2] } else { vec![] },
            |_| vec![],
            |l| l.iter().sum::<u32>() >= 3 && l.len() == 2,
            1_000,
        );
        assert_eq!(out.len(), 2);
        assert!(
            out.iter().sum::<u32>() >= 3 && out.iter().sum::<u32>() <= 4,
            "{out:?}"
        );
    }

    #[test]
    fn a_list_that_needs_every_step_is_left_whole() {
        let out = shrink(
            vec![1, 2, 3],
            |_| vec![],
            |_| vec![],
            |l| l.len() == 3,
            1_000,
        );
        assert_eq!(out, [1, 2, 3]);
    }

    #[test]
    fn stops_when_the_budget_is_spent() {
        let steps: Vec<u32> = (0..50).collect();
        let mut calls = 0;
        let few = shrink(
            steps.clone(),
            |_| vec![],
            |_| vec![],
            |l| {
                calls += 1;
                l.len() >= 3
            },
            5,
        );
        assert_eq!(calls, 5);
        assert!(few.len() > 3, "{few:?}");
        let many = shrink(steps, |_| vec![], |_| vec![], |l| l.len() >= 3, 1_000);
        assert_eq!(many.len(), 3);
    }
}
