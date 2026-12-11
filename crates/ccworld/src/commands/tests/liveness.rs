//! Tests for how the fleet's periodic probes are started.

use super::*;
use crate::testutil::{TempDir, answered};
use std::collections::BTreeMap;

#[test]
fn the_periodic_probe_is_asked_aside_only_where_it_costs_a_ps() {
    assert!(liveness_aside(true, None).is_none());
    let dir = TempDir::new("aside");
    let ps = dir.script("ps", "echo '42 00:05'");
    let mut ask = liveness_aside(false, Some(ps)).unwrap();
    let mut pending = ask(&[42], 100);
    let answer = answered(&mut pending);
    assert_eq!(answer, Some(BTreeMap::from([(42, 95)])));
}
