//! The raw bytes a terminal may send the app, by kind: pastes, control keys, escape sequences,
//! broken UTF-8, strings that never end, reports and a burst of one key.
//!
//! Must not know: how the bytes are read (the decoder, the reads they are cut into) or what a
//! key does in the app.

use ccworld::world::rng::Rng;

use super::pick;

/// What sort of bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BytesKind {
    /// A paste of 50 to 2000 characters in one read.
    Paste,
    /// Control characters, of which only a few act.
    Ctrl,
    /// Escape followed by a character, as Alt gives.
    Alt,
    /// Arrows, modified arrows, function keys and other cursor sequences.
    Csi,
    /// Broken, overlong and wide UTF-8.
    Utf8,
    /// A string that may never end, then keys.
    Osc,
    /// Focus, cursor and size reports, and clicks on notices.
    Report,
    /// A burst of one key.
    Keys,
}

/// Every kind, the common ones twice.
pub(crate) const KINDS: [BytesKind; 10] = [
    BytesKind::Paste,
    BytesKind::Ctrl,
    BytesKind::Alt,
    BytesKind::Csi,
    BytesKind::Csi,
    BytesKind::Utf8,
    BytesKind::Osc,
    BytesKind::Report,
    BytesKind::Report,
    BytesKind::Keys,
];

/// The most bytes the decoder holds of one unfinished sequence (`MAX_PENDING`), and the most it
/// drops looking for the end of a string (`SKIP_LIMIT`, sixteen times that).
const HELD: usize = ccworld_term::input::MAX_PENDING;

/// Characters of a paste: letters that act as keys in the map and are typed into a name, a space,
/// and characters that are wide or need two cells.
const PASTE: [char; 18] = [
    'a', 'b', 'j', 'k', 'r', 's', 'x', ' ', '\n', 'h', 'l', 'e', 'o', 'n', '港', '🚢', 'é', '1',
];

/// Bytes of one kind, drawn from `r`.
pub(crate) fn make(kind: BytesKind, r: &mut Rng) -> Vec<u8> {
    match kind {
        BytesKind::Paste => paste(r),
        BytesKind::Ctrl => ctrl(r),
        BytesKind::Alt => alt(r),
        BytesKind::Csi => csi(r),
        BytesKind::Utf8 => utf8(r),
        BytesKind::Osc => osc(r),
        BytesKind::Report => report(r),
        BytesKind::Keys => keys(r),
    }
}

/// A paste, mostly short; it holds `q` (which quits) in one of four.
fn paste(r: &mut Rng) -> Vec<u8> {
    let count = if r.below(4) == 0 {
        50 + r.below(1_950)
    } else {
        50 + r.below(250)
    };
    let quit = r.below(4) == 0;
    let mut out = String::new();
    for _ in 0..count {
        if quit && r.below(60) == 0 {
            out.push('q');
        } else {
            out.push(PASTE[pick(r, PASTE.len())]);
        }
    }
    if r.below(3) == 0 {
        out.insert_str(0, "\x1b[200~");
        out.push_str("\x1b[201~");
    }
    out.into_bytes()
}

/// One to six control characters; ^C is one of ten.
fn ctrl(r: &mut Rng) -> Vec<u8> {
    (0..=r.below(6))
        .map(|_| {
            if r.below(10) == 0 {
                0x03
            } else {
                u8::try_from(1 + r.below(26)).unwrap_or(1)
            }
        })
        .collect()
}

/// Escape and a character, once or twice.
fn alt(r: &mut Rng) -> Vec<u8> {
    const AFTER: [&str; 8] = ["x", "j", "r", "s", "q", "港", "\x1b", "["];
    let mut out = Vec::new();
    for _ in 0..=r.below(2) {
        out.push(0x1b);
        out.extend_from_slice(AFTER[pick(r, AFTER.len())].as_bytes());
    }
    out
}

/// A cursor-key or function-key sequence, or one made up.
fn csi(r: &mut Rng) -> Vec<u8> {
    const SEQUENCES: [&str; 14] = [
        "\x1b[A",
        "\x1b[B",
        "\x1b[C",
        "\x1b[D",
        "\x1b[1;5A",
        "\x1b[1;2D",
        "\x1b[Z",
        "\x1b[15~",
        "\x1b[97;5u",
        "\x1b[99;5u",
        "\x1bOA",
        "\x1bOP",
        "\x1b[?25h",
        "\x1b[1;9;7;3;2;1z",
    ];
    let mut out = Vec::new();
    for _ in 0..=r.below(4) {
        out.extend_from_slice(SEQUENCES[pick(r, SEQUENCES.len())].as_bytes());
    }
    out
}

/// Bytes that are not whole characters: cut, overlong, a surrogate, past the last code point, a
/// C1 control and a stray continuation, between wide characters.
fn utf8(r: &mut Rng) -> Vec<u8> {
    const PIECES: [&[u8]; 9] = [
        &[0xe2, 0x82],
        &[0xc0, 0xaf],
        &[0xed, 0xa0, 0x80],
        &[0xf4, 0x90, 0x80, 0x80],
        &[0x9b, b'2', b'J'],
        &[0x80],
        &[0xff],
        "港".as_bytes(),
        "🚢".as_bytes(),
    ];
    let mut out = Vec::new();
    for _ in 0..=r.below(5) {
        out.extend_from_slice(PIECES[pick(r, PIECES.len())]);
    }
    out
}

/// A string that is cut short, or runs to the decoder's limits, and keys after it.
fn osc(r: &mut Rng) -> Vec<u8> {
    const LENGTHS: [usize; 8] = [
        0,
        40,
        HELD - 8,
        HELD - 1,
        HELD,
        HELD + 1,
        HELD + 8,
        3 * HELD,
    ];
    let opener = ["\x1b]0;", "\x1bP", "\x1b_", "\x1b]99;i=ccw-1:p=report;"][pick(r, 4)];
    let mut out = opener.as_bytes().to_vec();
    // The limit itself is 16 times `HELD`; one draw in twelve goes that far.
    let len = if r.below(12) == 0 {
        [16 * HELD - 1, 16 * HELD, 16 * HELD + 1][pick(r, 3)]
    } else {
        LENGTHS[pick(r, LENGTHS.len())]
    };
    out.resize(out.len() + len, b'x');
    match r.below(4) {
        0 => out.push(0x07),
        1 => out.extend_from_slice(b"\x1b\\"),
        _ => {}
    }
    out.extend_from_slice(b"jk");
    out
}

/// A report the terminal sends by itself, a malformed one, or a click on a notice by its id.
fn report(r: &mut Rng) -> Vec<u8> {
    let clicks = [
        "\x1b]99;i=ccw-0:p=report;\x1b\\".to_string(),
        format!("\x1b]99;i=ccw-{}:p=report;\x1b\\", r.below(6)),
        "\x1b]99;i=ccw-99999;\x07".to_string(),
        "\x1b]99;i=bad id;\x07".to_string(),
        "\x1b]99;i=;\x07".to_string(),
    ];
    let fixed = [
        "\x1b[I",
        "\x1b[O",
        "\x1b[5;10R",
        "\x1b[0;0R",
        "\x1b[48t",
        "\x1b[48;;t",
        "\x1b[48;x;5t",
        "\x1b[48;70000;5t",
    ];
    let mut out = Vec::new();
    for _ in 0..=r.below(3) {
        let at = pick(r, fixed.len() + clicks.len());
        match fixed.get(at) {
            Some(one) => out.extend_from_slice(one.as_bytes()),
            None => out.extend_from_slice(clicks[at - fixed.len()].as_bytes()),
        }
    }
    out
}

/// Forty of one key (two when it is Enter, so that two switches may be pending).
fn keys(r: &mut Rng) -> Vec<u8> {
    const KEYS: [&[u8]; 6] = [b"j", b"k", b"\t", b"\x1b[Z", b"\x1b[A", b"\r"];
    let key = KEYS[pick(r, KEYS.len())];
    let times = if key == b"\r" { 2 } else { 40 };
    key.repeat(times)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draws(kind: BytesKind, n: u64) -> Vec<Vec<u8>> {
        (0..n).map(|s| make(kind, &mut Rng::new(s))).collect()
    }

    #[test]
    fn the_same_seed_gives_the_same_bytes_and_no_kind_is_empty() {
        for kind in KINDS {
            let a = draws(kind, 30);
            assert_eq!(a, draws(kind, 30), "{kind:?}");
            assert!(a.iter().all(|b| !b.is_empty()), "{kind:?}");
        }
    }

    #[test]
    fn pastes_are_between_fifty_and_two_thousand_characters_and_some_quit() {
        let all = draws(BytesKind::Paste, 200);
        let chars = |b: &Vec<u8>| {
            let text = String::from_utf8_lossy(b);
            let body = text.replace("\x1b[200~", "").replace("\x1b[201~", "");
            body.chars().count()
        };
        assert!(all.iter().all(|b| (50..=2_000).contains(&chars(b))));
        assert!(all.iter().any(|b| chars(b) > 500));
        let quitting = all.iter().filter(|b| b.contains(&b'q')).count();
        assert!((10..=100).contains(&quitting), "{quitting}");
    }

    #[test]
    fn control_bytes_stay_below_the_space_and_sometimes_hold_ctrl_c() {
        let all = draws(BytesKind::Ctrl, 100);
        assert!(all.iter().flatten().all(|b| (1..=26).contains(b)));
        assert!(all.iter().any(|b| b.contains(&3)));
        assert!(all.iter().any(|b| !b.contains(&3)));
    }

    #[test]
    fn alt_sequences_start_with_escape() {
        assert!(
            draws(BytesKind::Alt, 50)
                .iter()
                .all(|b| b.first() == Some(&0x1b) && b.len() >= 2)
        );
    }

    #[test]
    fn strings_reach_the_decoders_limits() {
        let lens: Vec<usize> = draws(BytesKind::Osc, 400).iter().map(Vec::len).collect();
        assert!(lens.iter().any(|l| *l > 16 * HELD));
        assert!(lens.iter().any(|l| (HELD..HELD + 12).contains(l)));
        assert!(lens.iter().any(|l| *l < 100));
        assert!(lens.iter().all(|l| *l <= 16 * HELD + 40));
    }

    #[test]
    fn a_burst_is_forty_keys_or_two_enters() {
        let all = draws(BytesKind::Keys, 60);
        assert!(all.iter().all(|b| b == &b"\r\r".to_vec() || b.len() >= 40));
        assert!(all.iter().any(|b| b == &b"\r\r".to_vec()));
        assert!(all.iter().any(|b| b.len() >= 40));
    }

    #[test]
    fn reports_and_broken_text_cover_each_piece() {
        let reports: Vec<u8> = draws(BytesKind::Report, 300).concat();
        let seen = |needle: &[u8]| reports.windows(needle.len()).any(|w| w == needle);
        assert!(seen(b"\x1b[I") && seen(b"\x1b[O") && seen(b"]99;i=ccw-"));
        let broken: Vec<u8> = draws(BytesKind::Utf8, 300).concat();
        assert!(broken.contains(&0x9b) && broken.contains(&0xff));
        let arrows: Vec<u8> = draws(BytesKind::Csi, 100).concat();
        assert!(arrows.windows(3).any(|w| w == b"\x1b[A"));
    }
}
