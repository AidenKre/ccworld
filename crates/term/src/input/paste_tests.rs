use super::{Decoder, PASTE_KEEP, PASTE_LIMIT};
use crate::{Input, Key};

const START: &[u8] = b"\x1b[200~";
const STOP: &[u8] = b"\x1b[201~";

fn keys(bytes: &[u8]) -> Vec<Input> {
    Decoder::new().feed(bytes)
}

fn k(c: char) -> Input {
    Input::Key(Key::Char(c))
}

fn text(s: &str) -> Input {
    Input::Paste(s.to_string())
}

fn pasted(body: &[u8]) -> Vec<u8> {
    [START, body, STOP].concat()
}

#[test]
fn a_paste_is_one_input_of_its_printable_text_and_no_key() {
    let all = b"q\r\ns\x03r\x1b[A\x1b]99;i=ab;\x07 \xc3\xa9\tz\x7f";
    let mut bytes = b"a".to_vec();
    bytes.extend(pasted(all));
    bytes.push(b'b');
    assert_eq!(
        keys(&bytes),
        vec![k('a'), text("qsr[A]99;i=ab; \u{e9}z"), k('b')]
    );
}

#[test]
fn a_paste_split_at_any_byte_gives_the_same_input() {
    let mut bytes = b"a".to_vec();
    // A two-byte, a three-byte and a four-byte character, and a combining mark.
    bytes.extend(pasted("q\r\u{e9}\x03港🚢e\u{301}\x1b[20z".as_bytes()));
    bytes.push(b'b');
    let want = vec![k('a'), text("q\u{e9}港🚢e\u{301}[20z"), k('b')];
    for cut in 0..=bytes.len() {
        let mut d = Decoder::new();
        let (first, second) = bytes.split_at(cut);
        let mut got = d.feed(first);
        got.extend(d.feed(second));
        assert_eq!(got, want, "split at {cut}");
    }
    let mut d = Decoder::new();
    let got: Vec<Input> = bytes.iter().flat_map(|b| d.feed(&[*b])).collect();
    assert_eq!(got, want, "one byte at a time");
}

#[test]
fn an_escape_inside_a_paste_is_left_out_and_restarts_the_end_marker_match() {
    let cases: [(&[u8], &str); 5] = [
        (b"x\x1b", "x"),
        (b"x\x1b[20", "x[20"),
        (b"x\x1b[201y", "x[201y"),
        (b"x\x1b\x1b[20", "x[20"),
        (b"x\x1b[2\x1b[20", "x[2[20"),
    ];
    for (body, want) in cases {
        let bytes = [pasted(body), b"q".to_vec()].concat();
        assert_eq!(keys(&bytes), vec![text(want), k('q')], "{body:?}");
    }
}

#[test]
fn marker_bytes_without_the_escape_are_ordinary_text() {
    assert_eq!(keys(&pasted(b"[201~ [200~")), vec![text("[201~ [200~")]);
}

#[test]
fn bytes_that_are_not_utf8_are_left_out() {
    // A lone continuation byte, a lead cut short by an ASCII byte, a lead cut short by another
    // lead, and a byte that starts nothing.
    let body = b"a\x80b\xc3z\xe6\xb8\xe6\xb8\xaf\xffc";
    assert_eq!(keys(&pasted(body)), vec![text("abz\u{6e2f}c")]);
}

#[test]
fn a_paste_with_nothing_printable_gives_no_input() {
    assert_eq!(keys(&pasted(b"")), vec![]);
    assert_eq!(keys(&pasted(b"\r\n\t\x03\x1b")), vec![]);
}

#[test]
fn a_paste_keeps_its_first_keep_characters_and_reads_on_to_the_marker() {
    let long = "é".repeat(PASTE_KEEP + 40) + "tail";
    let bytes = [pasted(long.as_bytes()), b"q".to_vec()].concat();
    let want = vec![text(&"é".repeat(PASTE_KEEP)), k('q')];
    assert_eq!(keys(&bytes), want);
    let mut d = Decoder::new();
    let got: Vec<Input> = bytes.chunks(7).flat_map(|c| d.feed(c)).collect();
    assert_eq!(got, want);
}

#[test]
fn control_characters_do_not_use_up_the_kept_characters() {
    let body = format!("{}{}", "\r\n".repeat(PASTE_KEEP), "ab");
    assert_eq!(keys(&pasted(body.as_bytes())), vec![text("ab")]);
}

#[test]
fn two_pastes_in_one_read_are_two_inputs() {
    let bytes = [pasted(b"one"), b"j".to_vec(), pasted(b"two")].concat();
    assert_eq!(keys(&bytes), vec![text("one"), k('j'), text("two")]);
}

#[test]
fn an_end_marker_with_no_start_is_ignored() {
    assert_eq!(keys(b"\x1b[201~q"), vec![k('q')]);
}

#[test]
fn flush_does_not_end_a_paste() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(&[START, b"q"].concat()), vec![]);
    assert_eq!(d.flush(), vec![]);
    assert_eq!(d.feed(b"q"), vec![]);
    assert_eq!(d.feed(&[STOP, b"z"].concat()), vec![text("qq"), k('z')]);
}

#[test]
fn a_paste_without_an_end_marker_gives_nothing_up_to_the_limit_and_then_keys_resume() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(START), vec![]);
    assert_eq!(d.feed(&vec![b'q'; PASTE_LIMIT - 1]), vec![]);
    // The byte that reaches the limit is the last one read; nothing of the paste is given.
    assert_eq!(d.feed(b"qz"), vec![k('z')]);
    assert_eq!(d.feed(b"q"), vec![k('q')]);
}

#[test]
fn a_paste_after_a_limited_one_is_read_too() {
    let mut d = Decoder::new();
    d.feed(START);
    assert_eq!(d.feed(&vec![b'q'; PASTE_LIMIT]), vec![]);
    assert_eq!(d.feed(&pasted(b"q")), vec![text("q")]);
}
