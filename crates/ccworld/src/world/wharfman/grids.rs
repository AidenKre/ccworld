//! The hand-drawn pixel grids of a man who meets the ships, and of his fire: a bearded man of
//! nine pixels in a yellow oilskin coat and sou'wester, seen from the side facing right, from
//! in front and from behind. The legs of his walk are drawn apart from the rest of him, as his
//! coat keeps its shape while they pass each other. See `sprite.rs` for the letters.
//!
//! Must not know: anything but the pictures.

/// Rows of pixels, top first.
pub(super) type Grid = &'static [&'static str];

/// How many pictures his walk from the side has: a step with each leg.
pub(super) const WALK: usize = 8;
/// How many pictures his walk towards the viewer or away has.
pub(super) const WALK_UP: usize = 4;
/// How many shapes the fire flickers through.
pub(super) const FLAMES: usize = 4;

/// The hat, the face, the coat and the hand the lantern hangs from, from the side.
pub(super) const SIDE: Grid = &[
    "..yyY....",
    ".yyyyYY..",
    ".s.FF....",
    "..sBB....",
    ".syyYYh..",
    ".syyY....",
    ".ssyY....",
];
/// The same from in front.
pub(super) const FRONT: Grid = &[
    "..yyY....",
    ".yyyyyY..",
    "..FFF....",
    "..BBB....",
    ".syByYh..",
    ".syyyY...",
    ".ssyyY...",
];
/// The same from behind: the hat's flap falls over the collar.
pub(super) const BACK: Grid = &[
    "..yyy....",
    ".yyyyyy..",
    ".sssss...",
    "..sss....",
    ".yysyyh..",
    ".yysyy...",
    ".ssgss...",
];
/// The lantern lifted beside the hat.
pub(super) const LIFTED: Grid = &[
    "..yyY..h.",
    ".yyyyYYL.",
    ".s.FFY.l.",
    "..sBBYY..",
    ".syyYY...",
    ".syyY....",
    ".ssyY....",
];
/// Both hands held out to the fire, its light down his front.
pub(super) const WARMING: Grid = &[
    "..yyY....",
    ".yyyyYO..",
    ".s.FF....",
    "..sBBO...",
    ".syyyOFF.",
    ".ssyyO...",
    ".ssyO....",
];
/// The hands rubbed together under the chin.
pub(super) const RUBBING: Grid = &[
    "..yyY....",
    ".yyyyYO..",
    ".s.FFF...",
    "..sBOF...",
    ".syyyO...",
    ".ssyyO...",
    ".ssyO....",
];

/// The legs of the walk from the side, `b` the near one. The foot that carries him moves back
/// one pixel from picture to picture, as he goes one pixel ahead, so it stays where it was
/// set down while the other is lifted past it.
pub(super) const STEPS: [Grid; WALK] = [
    &["..k.b....", "kk..bb..."],
    &[".kkb.....", "...bb...."],
    &["..bk.....", "..bb....."],
    &["..bkk....", ".bb......"],
    &["..b.k....", "bb..kk..."],
    &[".bbk.....", "...kk...."],
    &["..kb.....", "..kk....."],
    &["..kbb....", ".kk......"],
];
/// How far the lantern swings ahead of his hand in each of them.
pub(super) const SWING: [i32; WALK] = [0, 1, 1, 0, 0, -1, -1, 0];
/// The legs of the walk towards the viewer or away.
pub(super) const STEPS_UP: [Grid; WALK_UP] = [
    &["..k.b....", "....b...."],
    &["..k.b....", "..k.b...."],
    &["..k.b....", "..k......"],
    &["..k.b....", "..k.b...."],
];
/// How far the lantern swings out from his side in each of them.
pub(super) const SWING_UP: [i32; WALK_UP] = [0, 1, 1, 0];
/// The legs of a man who stands.
pub(super) const STANDING: Grid = &["..k.b....", "..k.bb..."];
/// The near foot lifted for a stamp.
pub(super) const NEAR_UP: Grid = &["..kbbb...", "..k......"];
/// The far foot lifted for a stamp.
pub(super) const FAR_UP: Grid = &[".kk.b....", "....bb..."];

/// The fire's shapes, over the same burning logs.
pub(super) const FIRES: [Grid; FLAMES] = [
    &["..L..", "..Ll.", ".LWl.", "lWWl.", "rlWlr", "wrlrm"],
    &[".....", ".L.l.", ".lWL.", "lWWl.", "rWWlr", "wrlrm"],
    &["...L.", "..lL.", ".lWl.", ".lWWl", "rlWlr", "wrlrm"],
    &[".l...", "..L..", ".LWl.", "lWWLl", "rlWWr", "wrlrm"],
];
