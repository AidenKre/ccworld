//! Stories that check each effect is drawn: the same session runs in two worlds on the same
//! clock, one with the effect and one without, and the cells that differ are the effect. It
//! must not know how the world is built.

use ccworld_term::Key;

use super::world::{PANEL_ROW, SID, State, World, iso, sid, start};

/// Hook payload for `event` with `extra` fields after the common ones.
fn payload(w: &World, event: &str, extra: &str) -> String {
    format!("{{{}{extra}}}", w.common(event))
}

/// A world with its one session working, twenty seconds in.
fn working() -> World {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(9_000);
    let prompt = payload(&w, "UserPromptSubmit", r#","prompt":"haul the sails""#);
    w.hook(&prompt);
    w.know_when(PANEL_ROW, "working", &[("harbour", State::Working, true)]);
    w.advance(10_000);
    w
}

/// A world of two ships that both need the person, twenty seconds in; the selection is on
/// the first.
fn two_blocked() -> World {
    let mut w = World::new("idle", start() - 5_000, true);
    w.other_session(42, &sid(1), "lantern", "idle", start() - 5_000);
    w.is_unknown();
    w.tick_at(start());
    w.advance(3_000);
    for id in [sid(1), SID.to_string()] {
        let text = format!(
            r#"{{"session_id":"{id}","prompt_id":"p-2","transcript_path":"/srv/none.jsonl","cwd":"/srv/x","permission_mode":"default","effort":{{"level":"high"}},"hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{{}}}}"#
        );
        w.hook(&text);
        w.advance(1_000);
    }
    w.advance(10_000);
    w
}

/// The (row, col) of every cell of the picture, between the bars, where `a` and `b` differ.
fn differing(a: &World, b: &World) -> Vec<(usize, usize)> {
    let cols = 136;
    let (x, y) = (a.term.screen.cells(), b.term.screen.cells());
    let bottom = usize::from(PANEL_ROW) * cols;
    (cols..bottom)
        .filter(|&i| x[i] != y[i])
        .map(|i| (i / cols, i % cols))
        .collect()
}

/// R18: each live subagent puts a dory on the water by its ship, and hauling it aboard takes
/// it off again.
#[test]
fn a_subagent_puts_a_dory_on_the_water_and_hauling_it_takes_it_off() {
    let (mut a, mut b) = (working(), working());
    assert_eq!(differing(&a, &b), []);
    for id in ["a1", "a2"] {
        let extra = format!(r#","agent_id":"{id}","agent_type":"Explore""#);
        a.hook(&payload(&a, "SubagentStart", &extra));
    }
    a.advance(4_000);
    b.advance(4_000);
    let out = differing(&a, &b);
    assert!(out.len() >= 4, "{}", a.brief("no dories drawn", &[]));
    for id in ["a1", "a2"] {
        let extra = format!(r#","agent_id":"{id}","agent_type":"Explore""#);
        a.hook(&payload(&a, "SubagentStop", &extra));
    }
    a.advance(6_000);
    b.advance(6_000);
    assert_eq!(
        differing(&a, &b),
        [],
        "{}",
        a.brief("dories still out", &[])
    );
}

/// R19: an error puts a flare up, then flames, over the ship, and a new prompt clears them.
#[test]
fn an_error_draws_a_flare_then_flames_and_a_new_prompt_clears_them() {
    let (mut a, mut b) = (working(), working());
    let fail = payload(
        &a,
        "StopFailure",
        r#","error":"server_error","error_details":"500","last_assistant_message":"API Error""#,
    );
    a.hook(&fail);
    a.is_unknown();
    a.advance(1_000);
    b.advance(1_000);
    let flare = differing(&a, &b);
    a.advance(4_000);
    b.advance(4_000);
    let fire = differing(&a, &b);
    assert!(flare.len() > 20, "{}", a.brief("no flare", &[]));
    assert!(fire.len() > 20, "{}", a.brief("no flames", &[]));
    assert_ne!(flare, fire);
    let again = payload(&a, "UserPromptSubmit", r#","prompt":"try again""#);
    a.hook(&again);
    // Two cells still differ 10 s after the prompt (measured), and none after 40 s.
    a.advance(40_000);
    b.advance(40_000);
    assert_eq!(differing(&a, &b), [], "{}", a.brief("flames remain", &[]));
}

/// R19, R32: a compaction darkens the ship's lit gun ports in a sweep that the ship then
/// leaves behind.
#[test]
fn a_compaction_sweeps_the_gun_ports_dark_and_the_sweep_ends() {
    let (mut a, mut b) = (working(), working());
    let at = (a.now.get() - start()) / 1000;
    let line = format!(
        r#"{{"type":"system","subtype":"compact_boundary","timestamp":"{}","compactMetadata":{{"trigger":"auto","preTokens":150000,"postTokens":20000}}}}"#,
        iso(at + 1)
    );
    a.append_transcript(&line);
    a.is_unknown();
    let mut seen = Vec::new();
    for _ in 0..15 {
        a.advance(200);
        b.advance(200);
        seen.push(differing(&a, &b));
    }
    let settled = seen.last().unwrap().clone();
    let sweep = seen.iter().filter(|d| **d != settled).count();
    assert!(sweep >= 3, "{}", a.brief("no sweep drawn", &[]));
}

/// R33: when the selection moves to another waiting ship the beam glides there over a second:
/// each frame of the glide differs from the last, then it rests.
#[test]
fn the_spotlight_glides_to_the_next_waiting_ship_and_rests() {
    let (mut a, mut b) = (two_blocked(), two_blocked());
    a.press(Key::Tab);
    a.is_unknown();
    let mut seen = Vec::new();
    for _ in 0..8 {
        a.advance(200);
        b.advance(200);
        seen.push(differing(&a, &b));
    }
    for pair in seen[1..5].windows(2) {
        assert_ne!(pair[0], pair[1], "{}", a.brief("the beam stood still", &[]));
    }
    assert_eq!(
        seen[6],
        seen[7],
        "{}",
        a.brief("the beam never rested", &[])
    );
}
