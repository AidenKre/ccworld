//! Tests for the band lines: where the bands begin, what a change writes, what staying put
//! writes (nothing), and that only a short id and band names appear.

use super::*;
use crate::debug::capture::{HOME, capture, capture_own};
use crate::model::types::{Activity, CacheClock, Session};
use crate::ui::cold::chill;
use crate::world::effects::ShipFx;
use crate::world::fleet_draw::ShipDraw;
use crate::world::ship::{Rig, Sails, ShipLook};

const HOUR: u64 = 3_600_000;
const SENT: u64 = 5_000_000;

fn session(id: &str, cache: Option<CacheClock>) -> Session {
    Session {
        id: id.to_string(),
        pid: 1,
        cwd: format!("{HOME}/secret-project").into(),
        name: "Quokka Audit".to_string(),
        activity: Activity::Working,
        model: None,
        branch: None,
        context: None,
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: Some("deleting the production database".to_string()),
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache,
        sign_ms: None,
    }
}

fn placed(ship_idx: usize, cold: u16) -> Placed {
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
            fx: ShipFx {
                cold,
                ..ShipFx::default()
            },
        },
    }
}

fn view(ids: &[&str]) -> FleetView {
    let ships: Vec<Session> = ids.iter().map(|id| session(id, None)).collect();
    FleetView {
        total: ships.len(),
        ships,
        ..FleetView::default()
    }
}

#[test]
fn the_bands_are_warm_at_nothing_cold_when_full_and_freezing_between() {
    assert_eq!(Band::of(0), Band::Warm);
    assert_eq!(Band::of(1), Band::Freezing);
    assert_eq!(Band::of(FULL - 1), Band::Freezing);
    assert_eq!(Band::of(FULL), Band::Cold);
    assert_eq!(Band::of(u16::MAX), Band::Cold);
    let names = [Band::Warm, Band::Freezing, Band::Cold].map(Band::name);
    assert_eq!(names, ["warm", "freezing", "cold"]);
}

#[test]
fn a_ship_changing_band_writes_one_line_and_staying_in_it_writes_none() {
    let v = view(&["cbkxk1m1-tail"]);
    let mut bands = Bands::default();
    let got = capture(Level::Debug, || {
        bands.note(&[placed(0, 0)], &v);
        bands.note(&[placed(0, 0)], &v);
        bands.note(&[placed(0, 40)], &v);
        bands.note(&[placed(0, 90)], &v);
        bands.note(&[placed(0, FULL)], &v);
        bands.note(&[placed(0, 0)], &v);
    });
    let lines = got.find("cold", "band", "cbkxk1m1");
    let tails: Vec<&str> = lines
        .iter()
        .map(|l| l.split(r#""fields":"#).nth(1).unwrap())
        .collect();
    assert_eq!(
        tails,
        [
            r#"{"id":"cbkxk1m1","from":"warm","to":"freezing","amount":40}}"#,
            r#"{"id":"cbkxk1m1","from":"freezing","to":"cold","amount":256}}"#,
            r#"{"id":"cbkxk1m1","from":"cold","to":"warm","amount":0}}"#,
        ]
    );
    assert!(lines[0].contains(r#""level":"debug""#));
}

#[test]
fn a_ship_first_seen_already_cold_says_so_and_one_first_seen_warm_does_not() {
    let v = view(&["cbkxk2m1", "cbkxk2m2"]);
    let mut bands = Bands::default();
    let got = capture(Level::Debug, || {
        bands.note(&[placed(0, FULL), placed(1, 0)], &v);
    });
    let cold = got.find("cold", "band", "cbkxk2m1");
    assert!(cold[0].ends_with(r#""from":"new","to":"cold","amount":256}}"#));
    assert_eq!(got.find("cold", "band", "cbkxk2m2").len(), 0);
}

#[test]
fn a_ship_that_goes_and_returns_is_first_seen_again() {
    let v = view(&["cbkxk3m1"]);
    let mut bands = Bands::default();
    let got = capture(Level::Debug, || {
        bands.note(&[placed(0, 30)], &v);
        bands.note(&[], &v);
        bands.note(&[placed(0, 30)], &v);
    });
    assert_eq!(got.find("cold", "band", "cbkxk3m1").len(), 2);
}

#[test]
fn a_placed_ship_with_no_session_is_skipped() {
    let v = view(&["cbkxk4m1"]);
    let mut bands = Bands::default();
    let got = capture_own(Level::Debug, || bands.note(&[placed(5, 99)], &v));
    assert!(
        got.find("cold", "band", "")
            .iter()
            .all(|l| !l.contains("99"))
    );
    assert_eq!(bands.seen.len(), 0);
}

#[test]
fn info_writes_no_band_and_a_log_that_is_off_keeps_nothing() {
    let v = view(&["cbkxk5m1"]);
    let mut bands = Bands::default();
    let got = capture(Level::Info, || bands.note(&[placed(0, 99)], &v));
    assert_eq!(got.find("cold", "band", "cbkxk5m1").len(), 0);
    assert_eq!(bands.seen.len(), 0);
    let _off = crate::debug::capture::exclusive();
    bands.note(&[placed(0, 99)], &v);
    assert_eq!(bands.seen.len(), 0);
}

#[test]
fn a_cache_going_cold_through_the_clock_is_written_without_anything_private() {
    let clock = |sent_ms| {
        Some(CacheClock {
            sent_ms,
            lifetime_ms: HOUR,
            tokens: 158_000,
        })
    };
    let id = "cbkxk6m1-0000-4000-8000-000000000001";
    let mut bands = Bands::default();
    let got = capture(Level::Debug, || {
        // Sent 40, 55 and 61 minutes before each look: warm, freezing, cold.
        for ago_min in [40, 55, 61] {
            let now = SENT + ago_min * 60_000;
            let mut v = view(&[id]);
            v.ships[0].cache = clock(SENT);
            let mut ships = [placed(0, 0)];
            chill(&mut ships, &v, now);
            bands.note(&ships, &v);
        }
    });
    let lines = got.find("cold", "band", "cbkxk6m1");
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains(r#""from":"warm","to":"freezing""#));
    assert!(lines[1].contains(r#""from":"freezing","to":"cold""#));
    let text = got.text();
    for private in ["Quokka", "production", "secret-project", HOME, "0000-4000"] {
        assert!(!text.contains(private), "{private}: {text}");
    }
}
