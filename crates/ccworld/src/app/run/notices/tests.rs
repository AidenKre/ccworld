//! Tests for when a refused notice is still worth sending.

use super::*;
use crate::model::types::{BlockReason, PlanLimit};

fn notice(kind: NoticeKind) -> Notice {
    Notice {
        id: "ccw-1".to_owned(),
        kind,
        session_id: None,
        pid: None,
        since_ms: 0,
    }
}

fn limit(resets_at_s: u64) -> PlanLimit {
    PlanLimit {
        window: "5h".to_owned(),
        resets_at_s,
        hit_ms: 0,
    }
}

#[test]
fn a_plan_limit_is_due_only_while_that_limit_is_in_force() {
    let hit = notice(NoticeKind::PlanLimit(limit(100)));
    let in_force = |plan_limit| FleetView {
        plan_limit,
        ..FleetView::default()
    };
    assert!(still_due(&hit, &in_force(Some(limit(100)))));
    assert!(!still_due(&hit, &in_force(Some(limit(200)))));
    assert!(!still_due(&hit, &in_force(None)));
}

#[test]
fn a_notice_about_a_session_that_has_ended_is_not_due() {
    let view = FleetView::default();
    let blocked = notice(NoticeKind::Blocked(BlockReason::Question));
    let failed = notice(NoticeKind::Errored("overloaded".to_owned()));
    assert!(!still_due(&blocked, &view));
    assert!(!still_due(&failed, &view));
}
