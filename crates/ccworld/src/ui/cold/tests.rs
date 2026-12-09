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
