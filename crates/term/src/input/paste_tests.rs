use super::{Decoder, PASTE_LIMIT};
use crate::{Input, Key};

const START: &[u8] = b"\x1b[200~";
const STOP: &[u8] = b"\x1b[201~";

fn keys(bytes: &[u8]) -> Vec<Input> {
    Decoder::new().feed(bytes)
}

fn k(c: char) -> Input {
    Input::Key(Key::Char(c))
}

fn pasted(text: &[u8]) -> Vec<u8> {
    [START, text, STOP].concat()
}

#[test]
fn a_paste_is_dropped_whole_whatever_it_holds() {
    let all = b"q\r\ns\x03r\x1b[A\x1b]99;i=ab;\x07 \xc3\xa9";
    let mut bytes = b"a".to_vec();
    bytes.extend(pasted(all));
    bytes.push(b'b');
    assert_eq!(keys(&bytes), vec![k('a'), k('b')]);
}

#[test]
fn a_paste_split_at_any_byte_is_dropped_whole() {
    let mut bytes = b"a".to_vec();
    bytes.extend(pasted(b"q\r\x03s"));
    bytes.push(b'b');
    let want = vec![k('a'), k('b')];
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
fn an_escape_inside_a_paste_restarts_the_end_marker_match() {
    for text in [&b"\x1b"[..], b"\x1b[20", b"\x1b[201x", b"\x1b\x1b[20"] {
        let bytes = [pasted(text), b"q".to_vec()].concat();
        assert_eq!(keys(&bytes), vec![k('q')], "{text:?}");
    }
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
    assert_eq!(d.feed(&[STOP, b"z"].concat()), vec![k('z')]);
}

#[test]
fn a_paste_without_an_end_marker_is_dropped_up_to_the_limit_and_then_keys_resume() {
    let mut d = Decoder::new();
    assert_eq!(d.feed(START), vec![]);
    assert_eq!(d.feed(&vec![b'q'; PASTE_LIMIT - 1]), vec![]);
    // The byte that reaches the limit is the last one dropped.
    assert_eq!(d.feed(b"qz"), vec![k('z')]);
    assert_eq!(d.feed(b"q"), vec![k('q')]);
}

#[test]
fn a_paste_after_a_limited_one_is_dropped_too() {
    let mut d = Decoder::new();
    d.feed(START);
    assert_eq!(d.feed(&vec![b'q'; PASTE_LIMIT]), vec![]);
    assert_eq!(d.feed(&pasted(b"q")), vec![]);
}
