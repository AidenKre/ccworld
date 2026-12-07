//! Tests that an Error is cleared only by a line stamped after it.

use super::tests::{W, check_polls, error, quiet};

/// Rows `name: [first poll] then late line => want;`.
macro_rules! polls {
    ($($name:literal: [$($e:expr),*] then $late:literal => $want:expr;)*) => {
        $(check_polls($name, &[$($e),*], $late, $want);)*
    };
}

#[test]
fn a_line_stamped_before_an_error_never_clears_it() {
    polls! {
        "an earlier turn's end": ["500 StopFailure e=x"] then "400 Stop"
            => quiet(error("x", 500));
        "the failed turn's own prompt": ["500 StopFailure e=x"] then "450 UserPromptSubmit"
            => quiet(error("x", 500));
        "a newer prompt still clears it": ["500 StopFailure e=x"] then "600 UserPromptSubmit"
            => quiet(W);
    }
}
