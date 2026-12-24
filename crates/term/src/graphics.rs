//! The kitty graphics protocol: small pictures uploaded once and placed over the cells, and
//! the one record of which are uploaded and placed (docs/decisions/0180, 0183).
//!
//! Must not know: what the pictures show, or what covers them.

use crate::diff::{SYNC_BEGIN, SYNC_END};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

mod picture;
#[cfg(test)]
mod tests;
mod zlib;

pub use picture::Picture;

/// Asks a terminal whether it shows images: it answers `OK` for image 31, or nothing.
pub const QUERY: &[u8] = b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\";

/// The first image id. High, so that it is unlikely to be the id of an image another program
/// left on the screen.
const FIRST_ID: u32 = 0x6363_7700;

/// How many image ids there are: more pictures than this are never on the screen at once, and
/// one range of this size is what the way out deletes.
const IDS: u32 = 256;

/// The most base64 bytes in one command, which the protocol sets.
const CHUNK: usize = 4096;

/// How many [`Layer::set`]s an image nothing shows is kept for: 12 s at five frames a second,
/// three turns of the longest loop of pictures (a fire's 4 s), so a loop is uploaded once.
const KEEP: u64 = 60;

/// A rectangle of cells: left column, top row, columns and rows.
pub type Cells = (u16, u16, u16, u16);

/// One picture to show over the cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    /// Stays the same while the same thing is shown, so that it is moved, not drawn anew.
    pub key: (u64, u32),
    /// What is shown.
    pub picture: Arc<Picture>,
    /// Picture pixels from the window's left edge to the picture's; less than 0 cuts it.
    pub x: i32,
    /// Picture pixels from the window's top edge to the picture's; less than 0 cuts it.
    pub y: i32,
    /// What it lies over: a sprite with more lies over one with less.
    pub z: i32,
    /// The cells it is shown in, when not wherever it reaches: the rest of it is cut away.
    pub clip: Option<Cells>,
}

/// Where and what one placement shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Spot {
    /// The image; 0 until it is known.
    image: u32,
    col: i32,
    row: i32,
    /// Offset inside the cell.
    offset: (i32, i32),
    /// The part of the image shown, `(x, y, width, height)`, when something cuts it.
    part: Option<(i32, i32, i32, i32)>,
    z: i32,
}

impl Spot {
    /// The spot of `s` in cells of `cell` pixels; `None` when nothing of it is to be seen.
    fn of(s: &Sprite, cell: (u16, u16)) -> Option<Spot> {
        let (cw, ch) = (i32::from(cell.0.max(1)), i32::from(cell.1.max(1)));
        let (width, height) = s.picture.device(cell);
        let (width, height) = (i32::try_from(width).ok()?, i32::try_from(height).ok()?);
        let x0 = s.x.saturating_mul(cw).div_euclid(2);
        let y0 = s.y.saturating_mul(ch).div_euclid(4);
        let (mut left, mut top) = (x0.max(0), y0.max(0));
        let (mut right, mut bottom) = (x0.saturating_add(width), y0.saturating_add(height));
        if let Some((col, row, cols, rows)) = s.clip {
            let (col, row) = (i32::from(col), i32::from(row));
            left = left.max(col * cw);
            top = top.max(row * ch);
            right = right.min((col + i32::from(cols)) * cw);
            bottom = bottom.min((row + i32::from(rows)) * ch);
        }
        if left >= right || top >= bottom {
            return None;
        }
        let part = (left - x0, top - y0, right - left, bottom - top);
        Some(Spot {
            image: 0,
            col: left / cw,
            row: top / ch,
            offset: (left % cw, top % ch),
            part: (part != (0, 0, width, height)).then_some(part),
            z: s.z,
        })
    }
}

/// One image the terminal holds.
#[derive(Debug)]
struct Image {
    id: u32,
    picture: Arc<Picture>,
    /// The [`Layer::set`] it was last shown after.
    seen: u64,
}

/// What of the pictures is on the terminal's screen, and what is wanted there.
#[derive(Debug, Default)]
pub struct Layer {
    wanted: Vec<Sprite>,
    /// The cell size the images were sent for.
    cell: (u16, u16),
    images: Vec<Image>,
    /// The placement id and spot of each sprite on screen.
    placed: BTreeMap<(u64, u32), (u32, Spot)>,
    /// How many times [`Layer::set`] was called.
    sets: u64,
}

impl Layer {
    /// Wants exactly `sprites` shown from the next [`Layer::write`] on.
    pub fn set(&mut self, sprites: Vec<Sprite>) {
        self.wanted = sprites;
        self.sets += 1;
    }

    /// The screen was erased, which frees every image and placement.
    pub fn forget(&mut self) {
        self.images.clear();
        self.placed.clear();
    }

    /// Appends the commands that make the screen, of cells of `cell` pixels, show what is
    /// wanted: nothing for a sprite that has not moved or changed. A picture is sent once and
    /// kept while a sprite shows it, and for a while after. The cursor is left anywhere.
    pub fn write(&mut self, cell: (u16, u16), out: &mut Vec<u8>) {
        if cell != self.cell {
            // Sent for cells of another size, so of the wrong size now.
            if !self.images.is_empty() {
                drop_all(out);
            }
            self.forget();
            self.cell = cell;
        }
        let Layer {
            wanted,
            images,
            placed,
            sets,
            ..
        } = self;
        let mut spots: Vec<(&Sprite, Spot)> = wanted
            .iter()
            .filter_map(|s| {
                let mut spot = Spot::of(s, cell)?;
                spot.image = held(images, &s.picture).unwrap_or(0);
                Some((s, spot))
            })
            .collect();
        let kept: BTreeMap<(u64, u32), u32> = spots.iter().map(|(s, p)| (s.key, p.image)).collect();
        // Gone, or now another image: the old placement would stay under its own image.
        placed.retain(|key, (id, spot)| {
            let stays = kept.get(key) == Some(&spot.image);
            if !stays {
                command(out, &format!("a=d,d=i,i={},p={id},q=2", spot.image));
            }
            stays
        });
        // Before any upload: with every id held, one of this frame's images must not give
        // way to another.
        for image in images.iter_mut() {
            if spots.iter().any(|(_, spot)| spot.image == image.id) {
                image.seen = *sets;
            }
        }
        for (sprite, spot) in &mut spots {
            if spot.image == 0 {
                // An earlier sprite of this frame may have sent the same picture.
                spot.image = held(images, &sprite.picture).unwrap_or_else(|| {
                    let id = free_image(images, placed, out);
                    upload(out, id, &sprite.picture, cell);
                    images.push(Image {
                        id,
                        picture: Arc::clone(&sprite.picture),
                        seen: *sets,
                    });
                    id
                });
            }
            if let Some(image) = images.iter_mut().find(|i| i.id == spot.image) {
                image.seen = *sets;
            }
            let id = match placed.get(&sprite.key) {
                Some(&(_, was)) if was == *spot => continue,
                Some(&(id, _)) => id,
                None => free_id(placed),
            };
            place(out, id, spot);
            placed.insert(sprite.key, (id, *spot));
        }
        images.retain(|image| {
            let stays = sets.saturating_sub(image.seen) <= KEEP;
            if !stays {
                command(out, &format!("a=d,d=I,i={},q=2", image.id));
            }
            stays
        });
    }
}

/// The id of the image that holds `picture`, if one does.
fn held(images: &[Image], picture: &Arc<Picture>) -> Option<u32> {
    let same = |i: &&Image| Arc::ptr_eq(&i.picture, picture);
    let found = images.iter().find(same);
    found
        .or_else(|| images.iter().find(|i| *i.picture == **picture))
        .map(|i| i.id)
}

/// An image id nothing holds. With every id held, the image shown longest ago gives up its
/// own, with whatever still shows it.
fn free_image(
    images: &mut Vec<Image>,
    placed: &mut BTreeMap<(u64, u32), (u32, Spot)>,
    out: &mut Vec<u8>,
) -> u32 {
    let taken: BTreeSet<u32> = images.iter().map(|i| i.id).collect();
    if let Some(id) = (FIRST_ID..FIRST_ID + IDS).find(|id| !taken.contains(id)) {
        return id;
    }
    let Some(at) = (0..images.len()).min_by_key(|&at| images[at].seen) else {
        return FIRST_ID;
    };
    let id = images.swap_remove(at).id;
    command(out, &format!("a=d,d=I,i={id},q=2"));
    placed.retain(|_, (_, spot)| spot.image != id);
    id
}

/// The least placement id from 1 that no sprite on screen has.
fn free_id(placed: &BTreeMap<(u64, u32), (u32, Spot)>) -> u32 {
    let taken: BTreeSet<u32> = placed.values().map(|(id, _)| *id).collect();
    (1..u32::MAX).find(|id| !taken.contains(id)).unwrap_or(1)
}

impl Layer {
    /// Adds to `frame`, the bytes of a frame or nothing, what [`Layer::write`] writes for cells
    /// of `cell` device pixels, inside the frame's synchronized update, and says whether that
    /// was anything. `erased` says that the frame erases the screen, which forgets all first.
    /// With no `cell` nothing is added.
    pub fn append(&mut self, erased: bool, cell: Option<(u16, u16)>, frame: &mut Vec<u8>) -> bool {
        if erased {
            self.forget();
        }
        let Some(cell) = cell else { return false };
        let mut commands = Vec::new();
        self.write(cell, &mut commands);
        if commands.is_empty() {
            return false;
        }
        if frame.ends_with(SYNC_END) {
            frame.truncate(frame.len() - SYNC_END.len());
        } else {
            frame.extend_from_slice(SYNC_BEGIN);
        }
        frame.append(&mut commands);
        frame.extend_from_slice(SYNC_END);
        true
    }
}

/// Appends the command that deletes every image a [`Layer`] can upload, with its placements.
pub(crate) fn drop_all(out: &mut Vec<u8>) {
    let last = FIRST_ID + IDS - 1;
    command(out, &format!("a=d,d=R,x={FIRST_ID},y={last},q=2"));
}

/// Appends one command with no data.
fn command(out: &mut Vec<u8>, keys: &str) {
    out.extend_from_slice(b"\x1b_G");
    out.extend_from_slice(keys.as_bytes());
    out.extend_from_slice(b"\x1b\\");
}

fn place(out: &mut Vec<u8>, id: u32, spot: &Spot) {
    let mut text = format!("\x1b[{};{}H", spot.row + 1, spot.col + 1);
    out.extend_from_slice(text.as_bytes());
    text = format!("a=p,i={},p={id},", spot.image);
    // Writing to a `String` cannot fail.
    if let Some((x, y, w, h)) = spot.part {
        write!(text, "x={x},y={y},w={w},h={h},").ok();
    }
    let (x, y) = spot.offset;
    write!(text, "X={x},Y={y},z={},C=1,q=2", spot.z).ok();
    command(out, &text);
}

/// Appends the upload of `picture` as image `id`, at its size in cells of `cell` pixels,
/// deflated and in chunks.
fn upload(out: &mut Vec<u8>, id: u32, picture: &Picture, cell: (u16, u16)) {
    let data = base64(&zlib::pack(picture, cell));
    let mut chunks = data.as_bytes().chunks(CHUNK).peekable();
    let mut first = true;
    while let Some(chunk) = chunks.next() {
        let more = chunks.peek().is_some();
        out.extend_from_slice(b"\x1b_G");
        if first {
            let (w, h) = picture.device(cell);
            let head = format!("a=t,f=32,o=z,s={w},v={h},i={id},q=2,");
            out.extend_from_slice(head.as_bytes());
            first = false;
        }
        out.extend_from_slice(if more { b"m=1;" } else { b"m=0;" });
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\x1b\\");
    }
}

/// `data` in base64 with padding.
pub(crate) fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(data.len().div_ceil(3) * 4);
    for group in data.chunks(3) {
        let mut bytes = [0; 4];
        bytes[1..=group.len()].copy_from_slice(group);
        let n = u32::from_be_bytes(bytes);
        for i in 0..4 {
            let six = usize::try_from(n >> (18 - 6 * i) & 63).unwrap_or(0);
            text.push(if i <= group.len() {
                char::from(ALPHABET[six])
            } else {
                '='
            });
        }
    }
    text
}
