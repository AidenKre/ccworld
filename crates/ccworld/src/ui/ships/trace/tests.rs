//! Tests for the slot lines: what is written for a first berth, a move and a departure, and
//! that only the short id and slot names appear.

use super::*;
use crate::debug::capture::{HOME, capture};
use crate::model::types::{Activity, FleetView, Session};
use crate::ui::ships::{Harbour, ship_draws};

fn session(id: &str, activity: Activity) -> Session {
    Session {
        id: id.to_string(),
        pid: 1,
        cwd: format!("{HOME}/secret-project").into(),
        name: "Quokka Audit".to_string(),
        activity,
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
        cache: None,
        sign_ms: None,
    }
}

fn view(ships: Vec<Session>) -> FleetView {
    FleetView {
        total: ships.len(),
        ships,
        ..FleetView::default()
    }
}

#[test]
fn a_slot_is_named_by_its_area_and_number_and_a_missing_one_by_none() {
    assert_eq!(slot_text(None), "none");
    assert_eq!(slot_text(Some((Area::Fishing, 3))), "fishing/3");
    assert_eq!(slot_text(Some((Area::Anchorage, 0))), "anchorage/0");
    assert_eq!(slot_text(Some((Area::Pier, 11))), "pier/11");
}

#[test]
fn held_reads_each_ids_slot_in_the_order_asked() {
    let mut layout = Layout::new();
    layout.place(&[("a", Some(Area::Pier)), ("b", Some(Area::Fishing))]);
    assert_eq!(
        held(&layout, &[("b", None), ("zz", None), ("a", None)]),
        vec![Some((Area::Fishing, 0)), None, Some((Area::Pier, 0))]
    );
}

#[test]
fn only_a_ship_whose_slot_changed_is_written_with_where_from_and_where_to() {
    let before = vec![None, Some((Area::Pier, 0)), Some((Area::Fishing, 2))];
    let after = vec![
        Some((Area::Anchorage, 1)),
        Some((Area::Pier, 0)),
        Some((Area::Fishing, 1)),
    ];
    let got = capture(Level::Debug, || {
        let ships = [
            ("slkxk1m1-long", None),
            ("slkxk1m2-long", None),
            ("slkxk1m3-long", None),
        ];
        report(&ships, &before, &after);
    });
    let new = got.find("layout", "slot", "slkxk1m1");
    assert!(
        new[0].ends_with(r#""fields":{"id":"slkxk1m1","from":"none","to":"anchorage/1"}}"#),
        "{new:?}"
    );
    assert!(new[0].contains(r#""level":"debug""#));
    assert_eq!(got.find("layout", "slot", "slkxk1m2").len(), 0);
    let moved = got.find("layout", "slot", "slkxk1m3");
    assert!(
        moved[0].ends_with(r#""from":"fishing/2","to":"fishing/1"}}"#),
        "{moved:?}"
    );
    let info = capture(Level::Info, || {
        report(
            &[("slkxk1m4", None)],
            &vec![None],
            &vec![Some((Area::Pier, 0))],
        );
    });
    assert_eq!(info.find("layout", "slot", "slkxk1m4").len(), 0);
}

#[test]
fn drawing_ships_writes_their_berths_departures_and_moves_and_nothing_private() {
    let mut harbour = Harbour::default();
    let id = "slkxk2m1-0000-4000-8000-000000000001";
    let other = "slkxk2m2-0000-4000-8000-000000000002";
    let got = capture(Level::Debug, || {
        let both = view(vec![
            session(id, Activity::Working),
            session(other, Activity::Working),
        ]);
        ship_draws(&both, &mut harbour, 0);
        let one = view(vec![session(other, Activity::Done { since_ms: 5 })]);
        ship_draws(&one, &mut harbour, 200);
    });
    let first = got.find("layout", "slot", "slkxk2m1");
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(
        first[0].ends_with(r#""from":"none","to":"fishing/0"}}"#),
        "{first:?}"
    );
    let second = got.find("layout", "slot", "slkxk2m2");
    assert!(
        second
            .iter()
            .any(|l| l.contains(r#""from":"fishing/1","to":"calm/0""#)),
        "{second:?}"
    );
    let text = got.text();
    for private in ["Quokka", "production", "secret-project", HOME, "0000-4000"] {
        assert!(!text.contains(private), "{private}: {text}");
    }
}
