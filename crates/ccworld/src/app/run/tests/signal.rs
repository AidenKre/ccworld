//! Tests for ending the loop on a termination signal.

use super::*;

#[test]
fn a_signalled_terminal_ends_the_loop_within_one_poll_without_an_error() {
    let r = rig("run-signal");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    term.fake.signalled = Some(15);
    r.run(&mut app, &mut src, &mut term, 100).unwrap();
    assert_eq!(term.waits.len(), 1);
    assert_eq!(term.fake.frames.len(), 0);
}
