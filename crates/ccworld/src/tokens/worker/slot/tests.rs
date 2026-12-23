//! Tests for the slot: one value at most, and each end telling the other that it is gone.

use std::thread;

use super::*;

const LONG: Duration = Duration::from_secs(10);

#[test]
fn a_taker_gets_the_value_sent_last_and_only_once() {
    let (send, taker) = slot();
    assert_eq!(taker.take(), None);
    send.send(1).unwrap();
    send.send(2).unwrap();
    assert_eq!(taker.take(), Some(2));
    assert_eq!(taker.take(), None);
}

#[test]
fn a_send_fails_once_the_taker_is_gone() {
    let (send, taker) = slot();
    drop(taker);
    assert_eq!(send.send(1), Err(Unwanted));
}

#[test]
fn a_wait_ends_when_a_value_arrives_and_when_the_sender_goes() {
    let (send, taker) = slot();
    let sender = thread::spawn(move || {
        thread::sleep(Duration::from_millis(20));
        send.send(7).unwrap();
        thread::sleep(Duration::from_millis(20));
    });
    assert_eq!(taker.recv_timeout(LONG), Ok(7));
    assert_eq!(
        taker.recv_timeout(LONG),
        Err(RecvTimeoutError::Disconnected)
    );
    sender.join().unwrap();
}

#[test]
fn a_wait_with_nothing_sent_lasts_as_long_as_asked() {
    let (_send, taker) = slot::<u8>();
    let begun = Instant::now();
    let wait = Duration::from_millis(30);
    assert_eq!(taker.recv_timeout(wait), Err(RecvTimeoutError::Timeout));
    assert!(begun.elapsed() >= wait);
}
