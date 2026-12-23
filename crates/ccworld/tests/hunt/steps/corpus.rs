//! The values the generator picks from: the names a session may carry and the numbers worth
//! trying because the app changes behaviour at them (sizes, waits, clock jumps).
//!
//! Must not know: how a step is drawn or carried out. Every edge that mirrors an app constant
//! reads that constant, so that it cannot drift from it.

use ccworld::world::rng::Rng;
use ccworld_term::Key;

use super::{Ev, Fault, FocusMode, Line, pick};
use ccworld::app::run::{ASK_DEADLINE_MS, HOLD_MS, TICK_MS};
use ccworld::app::sources::LIVENESS_MS_PS;
use ccworld::app::state::FLASH_MS;

/// Names a session may carry: plain ones first (the oracle needs those), then the odd ones.
pub(crate) const NAMES: [&str; 22] = [
    "harbour",
    "dockside",
    "lantern",
    "",
    "   ",
    "🚢⚓🌊🌊🌊",
    "港口の船と灯台守りの記録",
    "bell\u{7}ring\u{1b}[31mred\u{9b}2J",
    "tab\there\nnew\rline",
    "e\u{301}e\u{301}\u{200d}\u{202e}rtl",
    "wide-name-that-goes-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on",
    "../../etc/passwd",
    // 39 narrow cells and one wide char: the 40-cell cut falls inside the wide char.
    "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLM港",
    "港口港口港口港口港口港口港口港口港口港口",
    "港口港口港口港口港口港口港口港口港口港口港",
    "한국어이름을붙인배",
    "ＦＵＬＬＷＩＤＴＨ",
    "👨\u{200d}👩\u{200d}👧\u{200d}👦🇯🇵👍🏽❤\u{fe0f}",
    "a\u{200b}b",
    "\u{200b}",
    "e\u{301}\u{301}\u{301}\u{301}\u{301}\u{301}\u{301}\u{301}",
    "שלום עולם",
];

/// The name that is long enough to fill any window.
pub(crate) const WIDE_NAME: u8 = 10;

/// The names the oracle can match to labels.
pub(crate) const PLAIN_NAMES: [u8; 3] = [0, 1, 2];

/// Names of wide characters, to be cut at 40 cells.
pub(crate) const CJK_NAMES: [u8; 6] = [6, 12, 13, 14, 15, 16];

/// Names that hold control characters, nothing visible, emoji sequences or reversed text.
pub(crate) const HOSTILE_NAMES: [u8; 13] = [3, 4, 5, 7, 8, 9, 10, 11, 17, 18, 19, 20, 21];

/// Window sizes at which the picture changes: one either side of the small-window and
/// fine-picture limits, and of the width at which the picture is first centred.
pub(crate) const SIZE_EDGES: [(u16, u16); 14] = [
    (135, 39),
    (135, 40),
    (136, 39),
    (137, 40),
    (137, 41),
    (136, 41),
    (199, 40),
    (200, 70),
    (271, 79),
    (272, 80),
    (273, 81),
    (272, 79),
    (271, 80),
    (273, 80),
];

/// Waits at which the app's timers fire: a tick, the hold, the flash and the answer deadline,
/// the liveness check, and the minute of a rate limit; each with one millisecond either side.
pub(crate) fn wait_edges() -> Vec<u32> {
    let ms = |v: u64| u32::try_from(v).unwrap_or(u32::MAX);
    let mut out = Vec::new();
    for at in [
        ms(TICK_MS),
        2 * ms(TICK_MS),
        ms(HOLD_MS),
        ms(FLASH_MS),
        ms(ASK_DEADLINE_MS),
        ms(LIVENESS_MS_PS),
        60_000,
    ] {
        out.extend([at - 1, at, at + 1]);
    }
    out.retain(|w| *w >= ms(TICK_MS));
    out.sort_unstable();
    out.dedup();
    out
}

/// Clock jumps, in seconds, that land on a threshold (five and ten seconds, a minute, the
/// half-hour replay cutoff, a day, the week of the prune) from either side.
pub(crate) fn jump_edges() -> Vec<i32> {
    let mut out = Vec::new();
    for at in [1, 5, 10, 60, 1_800, 86_400, 7 * 86_400] {
        out.extend([at - 1, at, at + 1]);
    }
    out.retain(|s| *s > 0);
    let back: Vec<i32> = out.iter().map(|s| -s).collect();
    out.extend(back);
    out.sort_unstable();
    out
}

/// Any hook event.
pub(crate) fn any_event(r: &mut Rng, seed: u64) -> Ev {
    const ALL: [Ev; 24] = [
        Ev::Start,
        Ev::Prompt,
        Ev::Permission,
        Ev::Question,
        Ev::Plan,
        Ev::Resolve,
        Ev::Stop,
        Ev::Fail,
        Ev::IdleNote,
        Ev::SubStart,
        Ev::SubStop,
        Ev::Compact,
        Ev::End,
        Ev::PermissionB,
        Ev::PermissionSub,
        Ev::ResolveB,
        Ev::ResolveSub,
        Ev::ResolveFail,
        Ev::StopBg,
        Ev::FailRate,
        Ev::PermNote,
        Ev::Resume,
        Ev::Clear,
        Ev::CompactStart,
    ];
    match r.below(12) {
        0 => Ev::Junk(seed),
        1 => Ev::Hostile(seed),
        _ => ALL[pick(r, ALL.len())],
    }
}

/// Any transcript line, a huge one rarely.
pub(crate) fn any_line(r: &mut Rng, seed: u64, huge: u32) -> Line {
    match r.below(26) {
        0..=3 => Line::User,
        4..=8 => Line::Tool,
        9..=10 => Line::Error,
        11..=12 => Line::Limit,
        13 => Line::Compact,
        14..=15 => Line::Torn(seed),
        16..=17 => Line::Garbage(seed),
        18..=21 => Line::Model(u8::try_from(r.below(4)).unwrap_or(0)),
        22 => Line::TurnEnd,
        23 => Line::NoQuota,
        _ => Line::Huge(1 + r.below(huge)),
    }
}

/// Words a terminal gives for why switching windows does not work.
const REMOTE_WORDS: [&str; 3] = [
    "remote control is off in kitty",
    "no kitty socket",
    "港 no window to reach",
];

/// Any change in the terminal's behaviour but its text scaling, which is the swarm's to give.
pub(crate) fn any_fault(r: &mut Rng) -> Fault {
    match r.below(16) {
        0..=2 => Fault::SwitchFails(r.below(2) == 0),
        3..=5 => Fault::NotifyFails(r.below(2) == 0),
        6..=8 => Fault::Remote([REMOTE_WORDS[pick(r, 3)], ""][pick(r, 2)].to_string()),
        9..=14 => Fault::Focus([FocusMode::Empty, FocusMode::Own, FocusMode::Never][pick(r, 3)]),
        _ => Fault::PresentFails,
    }
}

/// Any key, the quit keys rarely: a run that quits is over.
pub(crate) fn any_key(r: &mut Rng) -> Key {
    const CHARS: [char; 10] = ['r', 's', 'j', 'k', 'x', ' ', '港', '🚢', '\u{7}', '\u{1b}'];
    match r.below(40) {
        0 => Key::Char('q'),
        1 => Key::CtrlC,
        2..=5 => Key::Enter,
        6..=8 => Key::Tab,
        9 => Key::BackTab,
        10..=12 => Key::Esc,
        13..=14 => Key::Backspace,
        15..=18 => Key::Up,
        19..=22 => Key::Down,
        23..=26 => Key::Left,
        27..=30 => Key::Right,
        _ => Key::Char(CHARS[pick(r, CHARS.len())]),
    }
}
