use super::{Decoder, ESC, MAX_PENDING, SKIP_LIMIT};
use crate::{Input, Key};
use std::time::Duration;

fn keys(bytes: &[u8]) -> Vec<Input> {
    Decoder::new().feed(bytes)
}

fn k(key: Key) -> Input {
    Input::Key(key)
}

fn clicked(id: &str) -> Input {
    Input::NotificationClicked { id: id.to_string() }
}

#[test]
fn simple_bytes_map_to_keys() {
    assert_eq!(keys(b"\r"), vec![k(Key::Enter)]);
    assert_eq!(keys(b"\n"), vec![k(Key::Enter)]);
    assert_eq!(keys(b"\t"), vec![k(Key::Tab)]);
    assert_eq!(keys(&[0x7f]), vec![k(Key::Backspace)]);
    assert_eq!(keys(&[0x08]), vec![k(Key::Backspace)]);
    assert_eq!(keys(&[0x03]), vec![k(Key::CtrlC)]);
    let want = vec![k(Key::Char('h')), k(Key::Char('q')), k(Key::Char(' '))];
    assert_eq!(keys(b"hq "), want);
}

#[test]
fn other_control_bytes_are_ignored() {
    let want = vec![k(Key::Char('a'))];
    assert_eq!(keys(&[0x00, 0x01, 0x1a, 0x1f, b'a']), want);
}

#[test]
fn multi_byte_text_is_one_char() {
    assert_eq!(keys("å".as_bytes()), vec![k(Key::Char('å'))]);
    assert_eq!(keys("日".as_bytes()), vec![k(Key::Char('日'))]);
    assert_eq!(keys("😀".as_bytes()), vec![k(Key::Char('😀'))]);
}

#[test]
fn text_split_across_feeds_waits() {
    let mut d = Decoder::new();
    let b = "日".as_bytes();
    assert_eq!(d.feed(&b[..1]), vec![]);
    assert_eq!(d.feed(&b[1..2]), vec![]);
    assert_eq!(d.feed(&b[2..]), vec![k(Key::Char('日'))]);
}

#[test]
fn invalid_bytes_are_dropped() {
    let a = vec![k(Key::Char('a'))];
    assert_eq!(keys(&[0xff, b'a']), a);
    assert_eq!(keys(&[0x80, b'a']), a);
    assert_eq!(keys(&[0xc3, b'a']), a);
    assert_eq!(keys(&[0xe6, 0x97, b'a']), a);
    assert_eq!(keys(&[0xc2, 0x85]), vec![]);
}

#[test]
fn arrows_in_both_forms() {
    let want = [k(Key::Up), k(Key::Down), k(Key::Right), k(Key::Left)];
    assert_eq!(keys(b"\x1b[A\x1b[B\x1b[C\x1b[D"), want);
    assert_eq!(keys(b"\x1bOA\x1bOB\x1bOC\x1bOD"), want);
    assert_eq!(keys(b"\x1b[1;2A"), vec![k(Key::Up)]);
    assert_eq!(keys(b"\x1bOZ"), vec![]);
}

#[test]
fn page_keys_and_end_in_their_forms() {
    let want = [Key::PageUp, Key::PageDown, Key::End, Key::End, Key::End].map(k);
    assert_eq!(keys(b"\x1b[5~\x1b[6~\x1b[F\x1bOF\x1b[4~"), want);
    // Delete, Insert, Home and a page key with Ctrl are none of these.
    assert_eq!(keys(b"\x1b[3~\x1b[2~\x1b[H\x1b[5;5~\x1b[1;5F"), vec![]);
    let mut d = Decoder::new();
    assert_eq!(d.feed(b"\x1b[5"), vec![]);
    assert_eq!(d.feed(b"~"), vec![k(Key::PageUp)]);
}

#[test]
fn back_tab_split_over_feeds() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(b"\x1b["), vec![]);
    assert_eq!(d.feed(b"Z"), vec![k(Key::BackTab)]);
}

#[test]
fn alt_plus_an_ascii_key_is_no_input() {
    // Alt+q arrives as ESC q in one read; it is neither Esc nor q.
    assert_eq!(keys(b"\x1bq"), vec![]);
    assert_eq!(keys(b"\x1br"), vec![]);
    assert_eq!(keys(b"\x1b "), vec![]);
    assert_eq!(keys(b"\x1b~"), vec![]);
    assert_eq!(keys(b"\x1bqq"), vec![k(Key::Char('q'))]);
}

#[test]
fn a_control_byte_after_escape_is_its_own_key() {
    assert_eq!(keys(b"\x1b\x03"), vec![k(Key::Esc), k(Key::CtrlC)]);
    assert_eq!(keys(b"\x1b\r"), vec![k(Key::Esc), k(Key::Enter)]);
    assert_eq!(keys(b"\x1b\x7f"), vec![k(Key::Esc), k(Key::Backspace)]);
}

#[test]
fn escape_then_a_printable_byte_in_separate_feeds_is_still_alt() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(b"\x1b"), vec![]);
    assert_eq!(d.feed(b"q"), vec![]);
}

#[test]
fn escape_then_escape_or_a_wide_character_keeps_the_escape() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(b"\x1b\x1b"), vec![k(Key::Esc)]);
    assert_eq!(d.flush(), vec![k(Key::Esc)]);
    assert_eq!(
        keys("\x1b\u{e9}".as_bytes()),
        vec![k(Key::Esc), k(Key::Char('\u{e9}'))]
    );
}

#[test]
fn escape_flushed_alone_then_a_key_is_esc_then_the_key() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(b"\x1b"), vec![]);
    assert_eq!(d.flush(), vec![k(Key::Esc)]);
    assert_eq!(d.feed(b"q"), vec![k(Key::Char('q'))]);
}

#[test]
fn resize_in_one_piece_and_in_three() {
    let want = vec![Input::Resize {
        cols: 272,
        rows: 80,
    }];
    assert_eq!(keys(b"\x1b[48;80;272;1600;4352t"), want);
    assert_eq!(keys(b"\x1b[48;80;272t"), want);
    let mut d = Decoder::new();
    assert_eq!(d.feed(b"\x1b[48;80"), vec![]);
    assert_eq!(d.feed(b";272;16"), vec![]);
    assert_eq!(d.feed(b"00;4352t"), want);
}

#[test]
fn malformed_resize_is_ignored() {
    assert_eq!(keys(b"\x1b[48;80t"), vec![]);
    assert_eq!(keys(b"\x1b[47;80;272t"), vec![]);
    assert_eq!(keys(b"\x1b[48;8:0;272t"), vec![]);
    assert_eq!(keys(b"\x1b[48;80;99999t"), vec![]);
}

#[test]
fn notification_click_both_terminators() {
    let want = vec![clicked("ccw-3")];
    assert_eq!(keys(b"\x1b]99;i=ccw-3;\x1b\\"), want);
    assert_eq!(keys(b"\x1b]99;i=ccw-3;\x07"), want);
    assert_eq!(keys(b"\x1b]99;i=ccw-3:p=report;\x1b\\"), want);
    assert_eq!(keys(b"\x1b]99;p=report:i=ccw-3;\x1b\\"), want);
    assert_eq!(keys(b"\x1b]99;i=a_b;\x07"), vec![clicked("a_b")]);
}

#[test]
fn notification_click_split_over_feeds() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(b"\x1b]99;i=ccw"), vec![]);
    assert_eq!(d.feed(b"-3;\x1b"), vec![]);
    assert_eq!(d.feed(b"\\"), vec![clicked("ccw-3")]);
}

#[test]
fn bad_notification_ids_pass_nothing() {
    assert_eq!(keys(b"\x1b]99;p=report;\x1b\\"), vec![]);
    assert_eq!(keys(b"\x1b]99;i=a;b;\x1b\\"), vec![]);
    assert_eq!(keys(b"\x1b]99;i=;\x1b\\"), vec![]);
    assert_eq!(keys(b"\x1b]99;i=a b;\x1b\\"), vec![]);
    assert_eq!(keys(b"\x1b]98;i=ccw;\x1b\\"), vec![]);
    assert_eq!(keys(b"\x1b]99\x1b\\"), vec![]);
    let long = format!("\x1b]99;i={};\x1b\\", "a".repeat(65));
    assert_eq!(keys(long.as_bytes()), vec![]);
    let edge = format!("\x1b]99;i={};\x1b\\", "a".repeat(64));
    assert_eq!(keys(edge.as_bytes()), vec![clicked(&"a".repeat(64))]);
}

#[test]
fn cut_short_string_does_not_swallow_what_follows() {
    assert_eq!(keys(b"\x1b]99;i=x\x1b[Z"), vec![k(Key::BackTab)]);
    assert_eq!(keys(b"\x1bPabc\x1b\\q"), vec![k(Key::Char('q'))]);
}

#[test]
fn cursor_report_and_focus() {
    let want = vec![Input::CursorReport { row: 12, col: 40 }];
    assert_eq!(keys(b"\x1b[12;40R"), want);
    assert_eq!(keys(b"\x1b[12R"), vec![]);
    assert_eq!(keys(b"\x1b[I"), vec![Input::FocusGained]);
    assert_eq!(keys(b"\x1b[O"), vec![Input::FocusLost]);
    assert_eq!(keys(b"\x1b[1I"), vec![]);
}

#[test]
fn unknown_sequences_are_consumed() {
    let a = vec![k(Key::Char('a'))];
    assert_eq!(keys(b"\x1b[199~a"), a);
    assert_eq!(keys(b"\x1b[?25ha"), a);
    assert_eq!(keys(b"\x1b[1\x01a"), a);
}

#[test]
fn flush_gives_lone_escape_and_drops_partials() {
    let mut d = Decoder::new();
    d.feed(b"\x1b");
    assert_eq!(d.flush(), vec![k(Key::Esc)]);
    assert_eq!(d.flush(), vec![]);
    d.feed(b"\x1b[4");
    assert_eq!(d.flush(), vec![]);
    assert_eq!(d.feed(b"a"), vec![k(Key::Char('a'))]);
}

/// An unfinished click report of exactly `len` bytes, whose id is `ab`.
fn partial_click(len: usize) -> Vec<u8> {
    let mut seq = b"\x1b]99;i=ab:x=".to_vec();
    seq.resize(len, b'0');
    seq
}

#[test]
fn pending_of_exactly_the_limit_is_kept() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(&partial_click(MAX_PENDING)), vec![]);
    assert_eq!(d.feed(b";\x1b\\"), vec![clicked("ab")]);
}

#[test]
fn pending_over_the_limit_drops_the_rest_of_the_string() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(&partial_click(MAX_PENDING + 1)), vec![]);
    assert_eq!(d.feed(b"qq"), vec![]);
    assert_eq!(d.feed(b"\x1b"), vec![]);
    assert_eq!(d.feed(b"\\q"), vec![k(Key::Char('q'))]);
}

#[test]
fn overflow_ending_on_esc_still_finds_the_terminator() {
    let mut d = Decoder::new();
    let mut seq = partial_click(MAX_PENDING);
    seq.push(ESC);
    assert_eq!(d.feed(&seq), vec![]);
    assert_eq!(d.feed(b"\\q"), vec![k(Key::Char('q'))]);
}

#[test]
fn pending_over_the_limit_drops_the_rest_of_a_csi() {
    let mut d = Decoder::new();
    let mut seq = b"\x1b[".to_vec();
    seq.resize(MAX_PENDING + 1, b'1');
    assert_eq!(d.feed(&seq), vec![]);
    assert_eq!(d.feed(b"11"), vec![]);
    assert_eq!(d.feed(b"Zq"), vec![k(Key::Char('q'))]);
}

#[test]
fn bel_ends_a_dropped_string() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(&partial_click(MAX_PENDING + 1)), vec![]);
    assert_eq!(d.feed(b"x\x07q"), vec![k(Key::Char('q'))]);
}

#[test]
fn dropping_is_bounded() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(&partial_click(MAX_PENDING + 1)), vec![]);
    assert_eq!(d.feed(&vec![b'x'; SKIP_LIMIT - 1]), vec![]);
    assert_eq!(d.feed(b"q"), vec![]);
    assert_eq!(d.feed(b"q"), vec![k(Key::Char('q'))]);
}

#[test]
fn dropping_is_bounded_across_feeds() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(&partial_click(MAX_PENDING + 1)), vec![]);
    for _ in 0..15 {
        assert_eq!(d.feed(&vec![b'x'; MAX_PENDING]), vec![]);
    }
    assert_eq!(d.feed(&vec![b'x'; MAX_PENDING - 1]), vec![]);
    assert_eq!(d.feed(b"q"), vec![]);
    assert_eq!(d.feed(b"q"), vec![k(Key::Char('q'))]);
}

#[test]
fn flush_ends_dropping() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(&partial_click(MAX_PENDING + 1)), vec![]);
    assert_eq!(d.flush(), vec![]);
    assert_eq!(d.feed(b"q"), vec![k(Key::Char('q'))]);
}

#[test]
fn pending_is_counted_across_feeds() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(&partial_click(MAX_PENDING)), vec![]);
    assert_eq!(d.feed(b"0"), vec![]);
    assert_eq!(d.feed(b"\x07q"), vec![k(Key::Char('q'))]);
}

#[test]
fn ss3_with_a_non_final_byte_is_escape_then_that_byte() {
    assert_eq!(
        keys(b"\x1bO1"),
        vec![k(Key::Esc), k(Key::Char('O')), k(Key::Char('1'))]
    );
    assert_eq!(
        keys(b"\x1bO\x01a"),
        vec![k(Key::Esc), k(Key::Char('O')), k(Key::Char('a'))]
    );
}

#[test]
fn ss3_split_across_feeds_waits() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(b"\x1bO"), vec![]);
    assert_eq!(d.feed(b"A"), vec![k(Key::Up)]);
}

#[test]
fn dcs_is_not_a_click() {
    assert_eq!(keys(b"\x1bP99;i=ab;\x1b\\"), vec![]);
}

#[test]
fn apc_pm_and_sos_are_consumed_silently() {
    assert_eq!(keys(b"\x1b_Gabc\x1b\\q"), vec![k(Key::Char('q'))]);
    assert_eq!(keys(b"\x1b^abc\x1b\\q"), vec![k(Key::Char('q'))]);
    assert_eq!(keys(b"\x1bXabc\x07q"), vec![k(Key::Char('q'))]);
    assert_eq!(keys(b"\x1b]99;i=ab;\x1b\\"), vec![clicked("ab")]);
}

#[test]
fn other_p_values_are_not_clicks() {
    assert_eq!(keys(b"\x1b]99;i=ab:p=close;\x1b\\"), vec![]);
    assert_eq!(keys(b"\x1b]99;p=close:i=ab;\x1b\\"), vec![]);
    assert_eq!(keys(b"\x1b]99;i=ab:p=;\x1b\\"), vec![]);
    assert_eq!(keys(b"\x1b]99;i=ab:p=report;\x1b\\"), vec![clicked("ab")]);
}

/// What `wait` gives, with a 50 ms idle time, after `bytes` were fed and `left` ms remain.
fn wait_after(bytes: &[u8], left: u64) -> Duration {
    let mut d = Decoder::new();
    d.feed(bytes);
    d.wait(Duration::from_millis(left), Duration::from_millis(50))
}

#[test]
fn with_nothing_unfinished_the_whole_time_left_is_waited_in_one_go() {
    let whole = Duration::from_millis(100);
    assert_eq!(wait_after(b"", 100), whole);
    assert_eq!(wait_after(b"j\x1b[A", 100), whole);
    // `flush` does not end a paste, so there is nothing to wake for.
    assert_eq!(wait_after(b"\x1b[200~ab", 100), whole);
}

#[test]
fn an_unfinished_sequence_cuts_the_wait_to_the_idle_time() {
    let idle = Duration::from_millis(50);
    assert_eq!(wait_after(b"\x1b", 100), idle);
    assert_eq!(wait_after(b"\x1b[", 100), idle);
    assert_eq!(wait_after(b"\x1b", 20), Duration::from_millis(20));
}

#[test]
fn an_oversized_sequence_being_dropped_cuts_the_wait_to_the_idle_time() {
    let mut junk = b"\x1b]99;".to_vec();
    junk.extend(std::iter::repeat_n(b'x', MAX_PENDING));
    assert_eq!(wait_after(&junk, 100), Duration::from_millis(50));
}

#[test]
fn no_byte_alone_or_in_pairs_panics() {
    for a in 0..=255u8 {
        let mut d = Decoder::new();
        d.feed(&[a]);
        d.flush();
        for b in 0..=255u8 {
            let mut d = Decoder::new();
            d.feed(&[a, b]);
            d.flush();
        }
    }
}
