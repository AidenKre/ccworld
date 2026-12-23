//! The kitty graphics protocol: small pictures uploaded once and placed over the cells, and
//! the one record of which are uploaded and placed (docs/decisions/0180).
//!
//! Must not know: what the pictures show, or what covers them.

use crate::diff::{SYNC_BEGIN, SYNC_END};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

#[cfg(test)]
mod tests;

/// Asks a terminal whether it shows images: it answers `OK` for image 31, or nothing.
pub const QUERY: &[u8] = b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\";

/// The id of the picture with key 0. High, so that it is unlikely to be the id of an image
/// another program left on the screen.
const FIRST_ID: u32 = 0x6363_7700;

/// The most base64 bytes in one command, which the protocol sets.
const CHUNK: usize = 4096;

/// A picture in device pixels: the terminal never scales it.
#[derive(Debug, PartialEq, Eq)]
pub struct Picture {
    /// Names the picture: two with one key are one image of the terminal's.
    pub key: u8,
    /// Width in pixels.
    pub width: u16,
    /// Height in pixels.
    pub height: u16,
    /// Red, green, blue and alpha of each pixel, row by row from the top.
    pub rgba: Vec<u8>,
}

/// One picture to show over the cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    /// Stays the same while the same thing is shown, so that it is moved, not drawn anew.
    pub key: (u64, u32),
    /// What is shown.
    pub picture: Arc<Picture>,
    /// Pixels from the window's left edge to the picture's; less than 0 cuts the picture.
    pub x: i32,
    /// Pixels from the window's top edge to the picture's; less than 0 cuts the picture.
    pub y: i32,
}

/// Where and what one placement shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Spot {
    image: u32,
    col: i32,
    row: i32,
    /// Offset inside the cell.
    offset: (i32, i32),
    /// The part of the image shown, `(x, y, width, height)`, when the window cuts it.
    part: Option<(i32, i32, i32, i32)>,
}

impl Spot {
    /// The spot of `s` in cells of `cell` pixels; `None` when nothing of it is in the window.
    fn of(s: &Sprite, cell: (u16, u16)) -> Option<Spot> {
        let (width, height) = (i32::from(s.picture.width), i32::from(s.picture.height));
        let (cut_x, cut_y) = ((-s.x).max(0), (-s.y).max(0));
        if cut_x >= width || cut_y >= height {
            return None;
        }
        let (cw, ch) = (i32::from(cell.0.max(1)), i32::from(cell.1.max(1)));
        let (x, y) = (s.x.max(0), s.y.max(0));
        let cut = cut_x > 0 || cut_y > 0;
        Some(Spot {
            image: FIRST_ID + u32::from(s.picture.key),
            col: x / cw,
            row: y / ch,
            offset: (x % cw, y % ch),
            part: cut.then_some((cut_x, cut_y, width - cut_x, height - cut_y)),
        })
    }
}

/// What of the pictures is on the terminal's screen, and what is wanted there.
#[derive(Debug, Default)]
pub struct Layer {
    wanted: Vec<Sprite>,
    /// The picture each uploaded image holds.
    uploaded: BTreeMap<u32, Arc<Picture>>,
    /// The placement id and spot of each sprite on screen.
    placed: BTreeMap<(u64, u32), (u32, Spot)>,
}

impl Layer {
    /// Wants exactly `sprites` shown from the next [`Layer::write`] on.
    pub fn set(&mut self, sprites: Vec<Sprite>) {
        self.wanted = sprites;
    }

    /// The screen was erased, which frees every image and placement.
    pub fn forget(&mut self) {
        self.uploaded.clear();
        self.placed.clear();
    }

    /// Appends the commands that make the screen, of cells of `cell` pixels, show what is
    /// wanted: nothing for a sprite that has not moved or changed. The cursor is left anywhere.
    pub fn write(&mut self, cell: (u16, u16), out: &mut Vec<u8>) {
        let spots: Vec<(&Sprite, Spot)> = self
            .wanted
            .iter()
            .filter_map(|s| Some((s, Spot::of(s, cell)?)))
            .collect();
        let kept: BTreeMap<(u64, u32), u32> = spots.iter().map(|(s, p)| (s.key, p.image)).collect();
        // Gone, or now another image: the old placement would stay under its own image.
        self.placed.retain(|key, (id, spot)| {
            let stays = kept.get(key) == Some(&spot.image);
            if !stays {
                command(out, &format!("a=d,d=i,i={},p={id},q=2", spot.image));
            }
            stays
        });
        for (sprite, spot) in spots {
            let held = self.uploaded.get(&spot.image);
            let fresh =
                !held.is_some_and(|p| Arc::ptr_eq(p, &sprite.picture) || **p == *sprite.picture);
            if fresh {
                upload(out, spot.image, &sprite.picture);
                self.uploaded
                    .insert(spot.image, Arc::clone(&sprite.picture));
                // Sending an image again removes its placements.
                self.placed.retain(|_, (_, p)| p.image != spot.image);
            }
            let id = match self.placed.get(&sprite.key) {
                Some(&(_, was)) if was == spot => continue,
                Some(&(id, _)) => id,
                None => free_id(&self.placed),
            };
            place(out, id, &spot);
            self.placed.insert(sprite.key, (id, spot));
        }
    }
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
    let last = FIRST_ID + u32::from(u8::MAX);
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
    write!(text, "X={x},Y={y},z=1,C=1,q=2").ok();
    command(out, &text);
}

/// Appends the upload of `picture` as image `id`, in chunks.
fn upload(out: &mut Vec<u8>, id: u32, picture: &Picture) {
    let data = base64(&picture.rgba);
    let mut chunks = data.as_bytes().chunks(CHUNK).peekable();
    let mut first = true;
    while let Some(chunk) = chunks.next() {
        let more = u8::from(chunks.peek().is_some());
        out.extend_from_slice(b"\x1b_G");
        if first {
            let (w, h) = (picture.width, picture.height);
            let head = format!("a=t,f=32,s={w},v={h},i={id},q=2,");
            out.extend_from_slice(head.as_bytes());
            first = false;
        }
        out.extend_from_slice(if more == 1 { b"m=1;" } else { b"m=0;" });
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\x1b\\");
    }
}

/// `data` in base64 with padding.
fn base64(data: &[u8]) -> String {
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
