//! Tests for the notifications `Kitty` sends.

use super::started;
use crate::{Notification, Terminal};
use std::io;

#[test]
fn notify_writes_the_notification_bytes() {
    let (mut kitty, out, _tx) = started();
    let n = Notification {
        id: "s-1".to_string(),
        title: "Ship waits".to_string(),
        body: "needs a yes".to_string(),
    };
    kitty.notify(&n).unwrap();
    assert_eq!(out.bytes(), crate::notify::notification_bytes(&n).unwrap());
}

#[test]
fn notify_with_a_bad_id_fails_and_writes_nothing() {
    let (mut kitty, out, _tx) = started();
    let n = Notification {
        id: "a;b".to_string(),
        title: "t".to_string(),
        body: "b".to_string(),
    };
    let err = kitty.notify(&n).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(out.len(), 0);
}
