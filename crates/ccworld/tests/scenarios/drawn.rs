//! Stories that check each effect is drawn: the same session runs in two worlds on the same
//! clock, one with the effect and one without, and the cells that differ are the effect. It
//! must not know how the world is built.

use ccworld::render::octant::octant_char;
use ccworld::ui::marker;
use ccworld::world::fleet_draw::HULL;
use ccworld_term::{Key, Sprite};

use super::settle::{Effect, bound_s};
use super::world::{PANEL_ROW, PID, SID, State, World, iso, sid, start};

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
    // A blank cell shows only its background, so a differing foreground there is not seen.
    // A cell drawn by a composer with another history may use the complement glyph with the
    // two colours exchanged: the same eight pixels, so a glyph is compared by its pixels.
    let look = |c: &Option<(char, _, usize)>| {
        c.as_ref()
            .map(|&(ch, st, _): &(char, ccworld_term::Style, usize)| {
                let ink = (0..=255u8).find(|&p| octant_char(p) == (ch, false));
                let pixels = ink.map(|p| {
                    std::array::from_fn::<_, 8, _>(|i| if p >> i & 1 == 1 { st.fg } else { st.bg })
                });
                let raw = pixels.is_none().then_some((ch, st.fg, st.bg));
                (raw, pixels, st.bold)
            })
    };
    (cols..bottom)
        .filter(|&i| look(&x[i]) != look(&y[i]))
        .map(|i| (i / cols, i % cols))
        .collect()
}

/// The (row, col) of every cell of the picture, between the bars, that shows a colour of the
/// selection marker in `w`, with the cells round each: the brackets' cells, which change with
/// the blink alone. The neighbours are taken too because a cell where a bar meets the beam's
/// light is encoded in a blend of the two, and the bars are contiguous, so such a cell always
/// touches one in the plain colour.
fn bracket_cells(w: &World) -> Vec<(usize, usize)> {
    let cols = 136;
    let lit: Vec<_> = (0..5).map(|i| marker::colour(i * 200)).collect();
    let cells = w.term.screen.cells();
    (cols..usize::from(PANEL_ROW) * cols)
        .filter(|&i| {
            cells[i]
                .as_ref()
                .is_some_and(|(_, st, _)| lit.contains(&st.fg) || lit.contains(&st.bg))
        })
        .map(|i| (i / cols, i % cols))
        .flat_map(|(row, col)| {
            (row.saturating_sub(1)..=row + 1)
                .flat_map(move |r| (col.saturating_sub(1)..=col + 1).map(move |c| (r, c)))
        })
        .collect()
}

/// R18: each live subagent puts a dory on the water by its ship, and hauling it aboard takes
/// it off again.
#[test]
fn a_subagent_puts_a_dory_on_the_water_and_hauling_it_takes_it_off() {
    let (mut a, mut b) = (working(), working());
    (a.term.pictures, b.term.pictures) = (true, true);
    assert_eq!(differing(&a, &b), []);
    for id in ["a1", "a2"] {
        let extra = format!(r#","agent_id":"{id}","agent_type":"Explore""#);
        a.hook(&payload(&a, "SubagentStart", &extra));
    }
    a.advance(4_000);
    b.advance(4_000);
    // A ship's own pictures have its part in their key; a dory's has its number in the crew.
    let dories = |w: &World| -> Vec<Sprite> {
        let all = w.term.sprites.iter();
        all.filter(|s| s.key.1 < HULL).cloned().collect()
    };
    assert!(b.term.sprites.iter().any(|s| s.key.1 == HULL), "no ship");
    let out = dories(&a);
    assert_eq!(out.len(), 2, "{}", a.brief("no dories drawn", &[]));
    assert_ne!(out[0].key, out[1].key);
    assert!(
        out[0].x != out[1].x || out[0].y != out[1].y,
        "one dory lies on the other"
    );
    assert!(out.iter().all(|d| d.picture.rgba.iter().any(|&v| v > 0)));
    assert_eq!(dories(&b), []);
    for id in ["a1", "a2"] {
        let extra = format!(r#","agent_id":"{id}","agent_type":"Explore""#);
        a.hook(&payload(&a, "SubagentStop", &extra));
    }
    a.advance(6_000);
    b.advance(6_000);
    assert_eq!(dories(&a), [], "{}", a.brief("dories still out", &[]));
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
    assert_eq!(differing(&a, &b), [], "{}", a.brief("worlds differ", &[]));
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
    // Smoke puffs live 4 s, so by then nothing of the error is left to see. (A blank cell
    // whose unseen foreground colour differs is not counted: `differing` ignores it.)
    a.advance(5_000);
    b.advance(5_000);
    assert_eq!(differing(&a, &b), [], "{}", a.brief("flames remain", &[]));
}

/// R19, R32: a compaction darkens the ship's lit gun ports in a sweep that the ship then
/// leaves behind.
#[test]
fn a_compaction_sweeps_the_gun_ports_dark_and_the_sweep_ends() {
    let (mut a, mut b) = (working(), working());
    assert_eq!(differing(&a, &b), [], "{}", a.brief("worlds differ", &[]));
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
    let sweep = seen.iter().filter(|d| !d.is_empty()).count();
    assert!(sweep >= 3, "{}", a.brief("no sweep drawn", &[]));
    assert_eq!(
        seen.last().unwrap(),
        &[],
        "{}",
        a.brief("the sweep never ended", &[])
    );
}

/// R33: when the selection moves to another waiting ship the beam glides there over a second:
/// each frame of the glide differs from the last, then it rests.
#[test]
fn the_spotlight_glides_to_the_next_waiting_ship_and_rests() {
    let (mut a, mut b) = (two_blocked(), two_blocked());
    assert_eq!(differing(&a, &b), [], "{}", a.brief("worlds differ", &[]));
    a.press(Key::Tab);
    a.is_unknown();
    let (mut seen, mut brackets) = (Vec::new(), Vec::new());
    for _ in 0..12 {
        a.advance(200);
        b.advance(200);
        seen.push(differing(&a, &b));
        brackets.push([bracket_cells(&a), bracket_cells(&b)].concat());
    }
    assert!(
        brackets.iter().all(|cells| !cells.is_empty()),
        "no brackets"
    );
    // Both worlds' brackets blink in place, so their cells, in either frame of a pair, are left
    // out: what still changes is the beam.
    for i in 1..4 {
        let blink = [&brackets[i][..], &brackets[i + 1][..]].concat();
        let beam = |cells: &[(usize, usize)]| {
            cells
                .iter()
                .filter(|c| !blink.contains(c))
                .copied()
                .collect::<Vec<_>>()
        };
        assert_ne!(
            beam(&seen[i]),
            beam(&seen[i + 1]),
            "{}",
            a.brief("the beam stood still", &[])
        );
    }
    // The marker's blink repeats every 5 frames, so a beam at rest shows the same picture a
    // whole blink later.
    assert_eq!(
        seen[6],
        seen[11],
        "{}",
        a.brief("the beam never rested", &[])
    );
}

/// A world of one idle ship, twenty seconds in.
fn idle() -> World {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(20_000);
    w
}

/// Two worlds that are the same until `trigger`; `b` gets it first and settles for 20 s, then
/// `a` gets it, so what differs from then on is the effect of the trigger and nothing else.
fn late(base: fn() -> World, trigger: fn(&mut World)) -> (World, World) {
    let (mut a, mut b) = (base(), base());
    assert_eq!(differing(&a, &b), [], "{}", a.brief("worlds differ", &[]));
    trigger(&mut b);
    a.advance(20_000);
    b.advance(20_000);
    trigger(&mut a);
    (a, b)
}

fn prompt(w: &mut World) {
    let p = payload(w, "UserPromptSubmit", r#","prompt":"haul the sails""#);
    w.hook(&p);
    w.is_unknown();
}

fn second_ship(w: &mut World) {
    w.other_session(42, &sid(1), "lantern", "idle", start() - 5_000);
    w.is_unknown();
    w.event();
}

fn ask(w: &mut World) {
    let p = payload(
        w,
        "PermissionRequest",
        r#","tool_name":"Bash","tool_input":{}"#,
    );
    w.hook(&p);
    w.is_unknown();
}

fn limit(w: &mut World) {
    let at = (w.now.get() - start()) / 1000;
    w.append_transcript(&super::rate_limit_line(at, start() / 1000 + 7200));
    w.is_unknown();
}

fn leave(w: &mut World) {
    let end = payload(w, "SessionEnd", r#","reason":"prompt_input_exit""#);
    w.hook(&end);
    w.remove_session(PID);
    w.is_unknown();
    w.event();
}

/// After `trigger` reaches `a` and had reached `b` twenty seconds before, the two worlds
/// differ one second on, and `a` has caught up with `b` within `effect`'s settle bound.
fn drawn_then_settles(base: fn() -> World, trigger: fn(&mut World), effect: Effect, what: &str) {
    let settle_s = bound_s(effect);
    let (mut a, mut b) = late(base, trigger);
    a.advance(1_000);
    b.advance(1_000);
    let out = differing(&a, &b);
    assert!(
        out.len() >= 10,
        "{}",
        a.brief(&format!("no {what} drawn"), &[])
    );
    a.advance(settle_s * 1_000);
    b.advance(settle_s * 1_000);
    assert_eq!(
        differing(&a, &b),
        [],
        "{}",
        a.brief(&format!("{what} still drawn"), &[])
    );
}

/// R10, R39: a ship that comes while ccworld runs sails in from the edge, and then lies where
/// the one that was always there lies. It takes 5 s to arrive and the wake and sea take the
/// rest.
#[test]
fn a_new_ship_sails_in_and_then_lies_in_its_place() {
    drawn_then_settles(idle, second_ship, Effect::SailIn, "sail-in");
}

/// R39: a ship that starts work sails out to the fishing grounds, sails set, and settles.
#[test]
fn a_ship_that_starts_work_sails_to_the_fishing_grounds_and_settles() {
    drawn_then_settles(idle, prompt, Effect::Voyage, "voyage");
}

/// R33, R39: a permission request sails the ship to the pier and lights the alarm lamp and
/// flag, and they settle.
#[test]
fn a_blocked_ship_sails_to_the_pier_and_the_alarm_lamp_lights() {
    drawn_then_settles(idle, ask, Effect::Alarm, "alarm lamp");
}

/// R39: a plan limit freezes the ship over and the ice spreads on the sea.
#[test]
fn a_plan_limit_freezes_the_ship_over_and_the_ice_settles() {
    drawn_then_settles(idle, limit, Effect::Freeze, "freeze");
}

/// R10, R39: a session that ends sails off as a ghost and is gone.
#[test]
fn a_session_that_ends_sails_off_and_is_gone() {
    drawn_then_settles(idle, leave, Effect::SailOff, "sail-off");
}
