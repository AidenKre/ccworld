//! The pictures over a composed frame (docs/decisions/0180, 0183, 0186, 0221, 0238): the fish
//! rack's, the ships', the owls' and the wharfmen's pictures with the cells each may show in,
//! and the dories that nothing covers. A cell is taken from the pictures when it is in a bar,
//! when the text layer writes it (the labels, and the cells the selection marker keeps), or
//! when a box is drawn over it. A ship's picture is shown in the cells it has left, and so are the rack's,
//! an owl's and a man's; a dory whose picture loses any cell is not shown at all.
//!
//! Must not know: terminal bytes, what the labels say.

use std::sync::Arc;

use ccworld_term::{Picture, Sprite};

use super::{ComposeInput, Composer};
use crate::render::octant::TextCell;
use crate::text;
use crate::ui::ships::{Harbour, Placed};
use crate::world::dory::{Afloat, Look};
use crate::world::fair::{Fair, MAX_SKATERS};
use crate::world::fleet_draw::{HULL, Piece};
use crate::world::geo::View;
use crate::world::owl::{Aloft, MAX_OWLS, Owls};
use crate::world::scene::Scene;
use crate::world::wharfman::{Call, PLACES, Print, SLOTS, Wharfmen};
use cut::{Area, Part};

mod cut;
#[cfg(test)]
mod tests;

// The men's pieces and the skaters' take keys the same number apart.
const _: () = assert!(MAX_SKATERS <= SLOTS as usize);

/// Picture pixels across and down a cell.
const CELL: (i32, i32) = (2, 4);

/// A rectangle of cells: left column, top row, columns and rows.
pub(crate) type Cells = (u16, u16, u16, u16);

/// What is shown over the last frame: the ships' pictures, the dories and the dories'
/// pictures, and the owls' pictures.
#[derive(Debug, Default)]
pub(super) struct Shown {
    /// Whether the ships are shown as pictures and left out of the cells.
    pub(super) on: bool,
    dories: Vec<Afloat>,
    pictures: [Option<Arc<Picture>>; Look::COUNT],
    /// The flock, kept from frame to frame.
    pub(super) flock: Owls,
    /// The owls' pictures of the last frame, the farthest first.
    owls: Vec<Part>,
    /// The men who meet the ships, kept from frame to frame.
    pub(super) men: Wharfmen,
    /// The frost fair on the ice, kept from frame to frame.
    pub(super) fair: Fair,
    /// The men's pictures of the last frame and their fires', the farthest first, and then the
    /// skaters' of the fair.
    ashore: Vec<Part>,
    /// The rack's picture and then the ships', the farthest ship's first.
    parts: Vec<Part>,
    /// For each row of cells, which of `parts` touch it.
    rows: Vec<Vec<usize>>,
}

/// The columns and rows the picture of `dory` touches, as inclusive (left, top, right, bottom).
fn touched(dory: &Afloat) -> Area {
    let (x, y, w, h) = dory.look.bounds();
    let (x, y) = (dory.at.0 + x, dory.at.1 + y);
    (
        x.div_euclid(CELL.0),
        y.div_euclid(CELL.1),
        (x + w - 1).div_euclid(CELL.0),
        (y + h - 1).div_euclid(CELL.1),
    )
}

/// `owl`'s picture with all its cells free. Its key is its slot under `u64::MAX`, which no
/// ship, dory or rack has.
fn flying(owl: Aloft) -> Part {
    let piece = Piece {
        key: (u64::MAX, u32::try_from(owl.slot).unwrap_or(0)),
        at: owl.at,
        picture: owl.picture,
        order: 0,
        foot: 0,
    };
    whole(&piece)
}

/// The picture `piece` with all its cells free.
fn whole(piece: &Piece) -> Part {
    Part::whole(piece, CELL)
}

/// Whether two areas of cells have a cell in common.
fn meets((x0, y0, x1, y1): Area, (left, top, right, bottom): Area) -> bool {
    x0 <= right && x1 >= left && y0 <= bottom && y1 >= top
}

impl Shown {
    /// Shows none.
    pub(super) fn clear(&mut self) {
        self.dories.clear();
        self.parts.clear();
        self.owls.clear();
        self.ashore.clear();
    }

    /// Brings what the scene paints of the life beside the ships to `input`'s moment, before it
    /// paints: the men's footprints and the tents of the fair.
    pub(super) fn stir(
        &mut self,
        scene: &mut Scene,
        ships: (&[Placed], &Harbour),
        input: &ComposeInput,
    ) {
        self.meet(scene, ships, input);
        self.pitch(scene, ships.0, input);
    }

    /// Takes the pictures of the owls and the skaters out at `input`'s moment over what `scene`
    /// has painted, all of them until [`Shown::keep`].
    pub(super) fn go_out(&mut self, scene: &Scene, input: &ComposeInput) {
        self.fly(scene.view(), input.view, input.t_ms);
        self.skate(scene, input);
    }

    /// Walks the men to `t_ms` for the ships of `calls` and takes their pictures over `view`,
    /// all of them until [`Shown::keep`]. Returns the footprints they have left there.
    pub(super) fn ashore(
        &mut self,
        view: &View,
        calls: &[Option<Call>; PLACES],
        t_ms: u64,
    ) -> &[Print] {
        self.men.walk(calls, t_ms);
        let (pieces, prints) = self.men.shown(view);
        self.ashore.clear();
        self.ashore.extend(pieces.iter().map(whole));
        prints
    }

    /// Adds the skaters' pictures to the men's, which they never meet.
    pub(super) fn join_ashore(&mut self, skaters: &[Piece]) {
        self.ashore.extend(skaters.iter().map(whole));
    }

    /// Takes the dories the scene has on the water and the pictures of its rack and its
    /// ships, all of them until [`Shown::keep`].
    pub(super) fn take(&mut self, afloat: &[Afloat], rack: Option<&Piece>, pieces: &[Piece]) {
        self.dories.clear();
        self.dories.extend_from_slice(afloat);
        self.parts.clear();
        let pieces = rack.into_iter().chain(pieces);
        self.parts.extend(pieces.map(whole));
    }

    /// Takes the pictures of the owls that are out, all of them until [`Shown::keep`].
    pub(super) fn aloft(&mut self, owls: Vec<Aloft>) {
        self.owls.clear();
        self.owls.extend(owls.into_iter().map(flying));
    }

    /// Keeps the dories that stay in the pixel rows `interior`, between the bars, and off
    /// every cell of `text`; and of the ships' and owls' pictures what lies in those rows, in
    /// the `cols` columns of the frame and off those cells.
    pub(super) fn keep(&mut self, text: &[TextCell], interior: (i32, i32), cols: u16) {
        let rows = (interior.0 / CELL.1, interior.1 / CELL.1);
        let window = (0, rows.0, i32::from(cols) - 1, rows.1);
        self.dories.retain(|d| {
            let (_, y0, _, y1) = touched(d);
            y0 >= rows.0 && y1 <= rows.1
        });
        let flying = self.owls.iter_mut().chain(&mut self.ashore);
        flying.for_each(|o| o.keep_to(window));
        self.rows.iter_mut().for_each(Vec::clear);
        for (i, part) in self.parts.iter_mut().enumerate() {
            part.keep_to(window);
            let (top, bottom) = (part.touched.1.max(rows.0), part.touched.3.min(rows.1));
            for row in usize::try_from(top).unwrap_or(0)..=usize::try_from(bottom).unwrap_or(0) {
                if self.rows.len() <= row {
                    self.rows.resize_with(row + 1, Vec::new);
                }
                self.rows[row].push(i);
            }
        }
        let few = self.owls.is_empty() && self.ashore.is_empty();
        if few && self.dories.is_empty() && self.parts.is_empty() {
            return;
        }
        for t in text {
            let (col, row) = (i32::from(t.col), i32::from(t.row));
            let cell = (col, row, col + i32::from(text::is_wide(t.ch)), row);
            self.dories.retain(|d| !meets(touched(d), cell));
            let few = self.owls.iter_mut().chain(&mut self.ashore);
            few.for_each(|o| o.lose(cell));
            for &i in self.rows.get(usize::from(t.row)).into_iter().flatten() {
                if let Some(part) = self.parts.get_mut(i) {
                    part.lose(cell);
                }
            }
        }
    }
}

/// Adds to `all` the placements of `part`'s picture at `z`: one of all of it, or one for each
/// rectangle of cells it has left, their keys `stride` apart.
fn place(all: &mut Vec<Sprite>, part: &Part, z: i32, stride: u32) {
    let piece = &part.piece;
    let sprite = |n: u32, clip: Option<Cells>| Sprite {
        key: (piece.key.0, piece.key.1 + n * stride),
        picture: Arc::clone(&piece.picture),
        x: piece.at.0,
        y: piece.at.1,
        z,
        clip,
    };
    match &part.free {
        None => all.push(sprite(0, None)),
        Some(free) => all.extend((0..).zip(free).map(|(n, &a)| sprite(n, Some(cells(a))))),
    }
}

/// The cells of `area`, which has no cell left of the first column or above the first row.
fn cells((left, top, right, bottom): Area) -> Cells {
    let side = |v: i32| u16::try_from(v).unwrap_or(0);
    (
        side(left),
        side(top),
        side(right - left + 1),
        side(bottom - top + 1),
    )
}

impl Composer {
    /// Shows the ships as pictures over the frames composed from now on, and leaves them out
    /// of the cells; or, with `false`, draws them in the cells again, as a terminal that
    /// lays no pictures over its cells needs them.
    pub fn set_pictures(&mut self, on: bool) {
        self.afloat.on = on;
    }

    /// Takes `cells` from the pictures, and stops showing the dories that touch them: a box
    /// has been drawn there over the last composed frame.
    pub(crate) fn cover(&mut self, (col, row, cols, rows): Cells) {
        let (left, top) = (i32::from(col), i32::from(row));
        let area = (
            left,
            top,
            left + i32::from(cols) - 1,
            top + i32::from(rows) - 1,
        );
        self.afloat.dories.retain(|d| !meets(touched(d), area));
        self.afloat.owls.iter_mut().for_each(|o| o.lose(area));
        self.afloat.ashore.iter_mut().for_each(|m| m.lose(area));
        self.afloat.parts.iter_mut().for_each(|p| p.lose(area));
    }

    /// The pictures to show over the last composed frame: each ship's in the cells it has
    /// left, a ship that is nearer over one that is farther and over the men ashore, a dory over
    /// the ships whose waterline it has passed, and the owls, which fly, over all of them.
    pub fn sprites(&mut self) -> Vec<Sprite> {
        let shown = &mut self.afloat;
        let mut all = Vec::with_capacity(shown.parts.len() + shown.dories.len() + shown.owls.len());
        for man in &shown.ashore {
            place(&mut all, man, man.piece.order, SLOTS);
        }
        for part in &shown.parts {
            place(&mut all, part, part.piece.order, 1);
        }
        let hulls = || shown.parts.iter().filter(|p| p.piece.key.1 == HULL);
        for d in &shown.dories {
            let picture =
                shown.pictures[d.look.index()].get_or_insert_with(|| Arc::new(d.look.picture()));
            let (x, y, _, _) = d.look.bounds();
            let behind = hulls().filter(|p| p.piece.foot <= d.at.1).count();
            all.push(Sprite {
                key: d.key,
                picture: Arc::clone(picture),
                x: d.at.0 + x,
                y: d.at.1 + y,
                // Over the pictures of the ships behind it, whose orders end below this.
                z: 8 * i32::try_from(behind).unwrap_or(0) + 1,
                clip: None,
            });
        }
        // Over the topmost order a dory can take.
        let aloft = 8 * i32::try_from(hulls().count()).unwrap_or(0) + 2;
        // An owl's pieces take keys `MAX_OWLS` apart, so no two owls' pieces share one.
        let stride = u32::try_from(MAX_OWLS).unwrap_or(u32::MAX);
        for (n, owl) in (0..).zip(&shown.owls) {
            place(&mut all, owl, aloft + n, stride);
        }
        all
    }
}
