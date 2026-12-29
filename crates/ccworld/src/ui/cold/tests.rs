use super::*;

const HOUR: u64 = 3_600_000;
const MIN: u64 = 60_000;

fn clock(lifetime_ms: u64, tokens: u64) -> CacheClock {
    CacheClock {
        sent_ms: 1_000_000,
        lifetime_ms,
        tokens,
    }
}

#[test]
fn an_hour_cache_starts_to_freeze_ten_minutes_before_it_expires() {
    let c = clock(HOUR, 158_000);
    assert_eq!(cold(&c, 1_000_000 + 50 * MIN - 1), None);
    let start = cold(&c, 1_000_000 + 50 * MIN).unwrap();
    assert_eq!(start.amount, 0);
    assert_eq!(start.left_ms, Some(10 * MIN));
    let half = cold(&c, 1_000_000 + 55 * MIN).unwrap();
    assert_eq!(half.amount, 128);
    assert_eq!(half.left_ms, Some(5 * MIN));
    assert_eq!(half.tokens, 158_000);
}

#[test]
fn an_expired_cache_is_fully_frozen_and_has_no_time_left() {
    let c = clock(HOUR, 158_000);
    let at = cold(&c, 1_000_000 + HOUR).unwrap();
    assert_eq!((at.amount, at.left_ms), (FULL, None));
    let later = cold(&c, 1_000_000 + 9 * HOUR).unwrap();
    assert_eq!((later.amount, later.left_ms), (FULL, None));
}

#[test]
fn a_five_minute_cache_freezes_over_its_last_half() {
    let c = clock(5 * MIN, 60_000);
    assert_eq!(cold(&c, 1_000_000 + 150_000 - 1), None);
    assert_eq!(cold(&c, 1_000_000 + 150_000).unwrap().amount, 0);
    assert_eq!(cold(&c, 1_000_000 + 225_000).unwrap().amount, 128);
    assert_eq!(cold(&c, 1_000_000 + 5 * MIN).unwrap().amount, FULL);
}

#[test]
fn a_small_conversation_or_an_unknown_lifetime_never_freezes() {
    assert_eq!(cold(&clock(HOUR, 49_999), 1_000_000 + 2 * HOUR), None);
    assert!(cold(&clock(HOUR, 50_000), 1_000_000 + 2 * HOUR).is_some());
    assert_eq!(cold(&clock(0, 158_000), 1_000_000 + 2 * HOUR), None);
}

#[test]
fn the_words_round_minutes_up_and_tokens_down() {
    let going = Cold {
        amount: 10,
        left_ms: Some(7 * MIN + 1),
        tokens: 158_999,
    };
    assert_eq!(label_text(&going), "cold in 8m");
    assert_eq!(
        panel_text(&going),
        "Cold in 8m. Any message keeps it warm; /compact is cheap now."
    );
    let gone = Cold {
        left_ms: None,
        ..going
    };
    assert_eq!(label_text(&gone), "cold 158k");
    assert_eq!(
        panel_text(&gone),
        "Cold. Next message re-reads 158k. /clear if you don't need the history."
    );
    let last = Cold {
        left_ms: Some(1),
        ..going
    };
    assert_eq!(label_text(&last), "cold in 1m");
}

fn session(cache: Option<CacheClock>) -> Session {
    Session {
        id: "a".into(),
        pid: 1,
        cwd: "x".into(),
        name: "api".into(),
        activity: crate::model::types::Activity::Working,
        model: None,
        branch: None,
        context: None,
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache,
        sign_ms: None,
    }
}

fn placed(ship_idx: usize) -> Placed {
    use crate::world::effects::ShipFx;
    use crate::world::fleet_draw::ShipDraw;
    use crate::world::ship::{Rig, Sails, ShipLook};
    Placed {
        ship_idx,
        pitch: None,
        berth: (0, 0),
        hang: None,
        draw: ShipDraw {
            look: ShipLook {
                rig: Rig::Brig,
                sails: Sails::Set,
                ports_lit: 0,
                ports_red: false,
                flag: None,
                masthead: None,
                seed: 1,
            },
            x: 0,
            y: 0,
            mirror: false,
            wake: false,
            cable: false,
            phase: 0,
            key: 1,
            fx: ShipFx::default(),
        },
    }
}

#[test]
fn chill_sets_each_ships_crystal_from_its_own_cache() {
    let at = |left: u64| {
        Some(CacheClock {
            sent_ms: 5_000_000 + left - HOUR,
            lifetime_ms: HOUR,
            tokens: 158_000,
        })
    };
    let mut view = FleetView {
        ships: vec![
            session(at(30 * MIN)),
            session(at(5 * MIN)),
            session(at(0)),
            session(None),
        ],
        ..FleetView::default()
    };
    let mut ships: Vec<Placed> = (0..4).map(placed).collect();
    // The last one points past the sessions: it has no cache, so it is bare.
    ships.push(placed(9));
    chill(&mut ships, &view, 5_000_000);
    let amounts: Vec<u16> = ships.iter().map(|p| p.draw.fx.cold).collect();
    assert_eq!(amounts, [0, 128, FULL, 0, 0]);
    // A ship that was frozen and whose cache is warm again thaws.
    view.ships[2] = session(at(30 * MIN));
    chill(&mut ships, &view, 5_000_000);
    assert_eq!(ships[2].draw.fx.cold, 0);
}
