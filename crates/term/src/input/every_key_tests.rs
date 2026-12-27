use super::{Decoder, PASTE_LIMIT};
use crate::porthole::{MAX_PASTE, Typed};
use crate::{Input, Key};

fn every(bytes: &[u8]) -> Vec<Input> {
    let mut decoder = Decoder::new();
    decoder.set_every_key(true);
    decoder.feed(bytes)
}

fn k(key: Key) -> Input {
    Input::Key(key)
}

fn whole(text: &str) -> Input {
    Input::WholePaste(Some(Typed::Paste(text.to_string())))
}

fn pasted(body: &[u8]) -> Vec<u8> {
    [b"\x1b[200~", body, b"\x1b[201~"].concat()
}

#[test]
fn every_control_key_is_told_apart() {
    let letters: Vec<u8> = (1..=26).collect();
    let got = every(&letters);
    let want: Vec<Input> = ('a'..='z')
        .map(|c| {
            k(match c {
                'c' => Key::CtrlC,
                'i' => Key::Tab,
                'm' => Key::Enter,
                c => Key::Ctrl(c),
            })
        })
        .collect();
    assert_eq!(got, want);
    assert_eq!(every(b"\x1d"), [k(Key::Ctrl(']'))]);
    assert_eq!(
        every(b"\x7f\x1b[Z\x1b[A"),
        [k(Key::Backspace), k(Key::BackTab), k(Key::Up)]
    );
}

#[test]
fn without_every_key_a_control_byte_is_as_before() {
    let mut decoder = Decoder::new();
    decoder.set_every_key(true);
    decoder.set_every_key(false);
    assert_eq!(decoder.feed(b"\x01\x0a\x1d"), [k(Key::Enter)]);
}

#[test]
fn a_whole_paste_keeps_its_lines_and_no_other_control_character() {
    let body = "one\r\ntwo\n\tthree\x03\x1b[31m\u{9b}é港";
    let got = every(&pasted(body.as_bytes()));
    assert_eq!(got, [whole("one\r\ntwo\n\tthree[31mé港")]);
    assert_eq!(every(&pasted(b"")), []);
    // A paste split between reads is still one.
    let bytes = pasted(b"a\nb");
    for cut in 1..bytes.len() {
        let mut decoder = Decoder::new();
        decoder.set_every_key(true);
        let mut got = decoder.feed(&bytes[..cut]);
        got.extend(decoder.feed(&bytes[cut..]));
        assert_eq!(got, [whole("a\nb")], "split at {cut}");
    }
}

#[test]
fn a_paste_over_the_limit_or_without_an_end_gives_none_of_its_text() {
    let full = "x".repeat(MAX_PASTE);
    assert_eq!(every(&pasted(full.as_bytes())), [whole(&full)]);
    let over = "x".repeat(MAX_PASTE + 1);
    assert_eq!(every(&pasted(over.as_bytes())), [Input::WholePaste(None)]);
    // A two-byte character that does not fit ends the paste as too long, not cut short.
    let odd = format!("{}é", "x".repeat(MAX_PASTE - 1));
    assert_eq!(every(&pasted(odd.as_bytes())), [Input::WholePaste(None)]);
    let mut endless = b"\x1b[200~".to_vec();
    endless.extend(vec![b'x'; PASTE_LIMIT]);
    assert_eq!(every(&endless).first(), Some(&Input::WholePaste(None)));
}

#[test]
fn a_paste_says_nothing_of_its_text_when_formatted() {
    let got = format!("{:?}", every(&pasted(b"secret")));
    assert_eq!(got, "[WholePaste(Some(Paste(..)))]");
}
