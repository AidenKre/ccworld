//! Tests for the bound on how much one `poll_input` call takes from the channel.

use super::{bytes, started};
use crate::kitty::MAX_DRAIN;
use crate::{Input, Key, Terminal};
use std::time::Duration;

#[test]
fn the_drain_bound_is_pinned() {
    assert_eq!(MAX_DRAIN, 4096);
}

#[test]
fn a_flood_is_handed_out_over_several_calls_and_nothing_is_lost() {
    let (mut kitty, _out, tx) = started();
    for i in 0..10_000u32 {
        let key = if i % 2 == 0 { b"j" } else { b"k" };
        bytes(&tx, key);
    }
    let mut sizes = Vec::new();
    let mut all = Vec::new();
    while all.len() < 10_000 && sizes.len() < 10 {
        let got = kitty.poll_input(Duration::from_secs(5));
        sizes.push(got.len());
        all.extend(got);
    }
    assert_eq!(sizes, [MAX_DRAIN, MAX_DRAIN, 10_000 - 2 * MAX_DRAIN]);
    let want: Vec<Input> = (0..10_000)
        .map(|i| Input::Key(Key::Char(if i % 2 == 0 { 'j' } else { 'k' })))
        .collect();
    assert_eq!(all, want);
    assert_eq!(kitty.poll_input(Duration::ZERO), Vec::new());
}

#[test]
fn a_flood_of_inputs_in_one_message_is_still_handed_out_whole() {
    let (mut kitty, _out, tx) = started();
    // One read can decode into more than the bound; the bound only stops taking messages.
    bytes(&tx, &[b'q'; 5000]);
    bytes(&tx, b"z");
    assert_eq!(kitty.poll_input(Duration::from_secs(5)).len(), 5000);
    assert_eq!(
        kitty.poll_input(Duration::from_secs(5)),
        [Input::Key(Key::Char('z'))]
    );
}
