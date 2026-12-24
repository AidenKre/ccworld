//! Tests for the pictures over the cells: what a frame, a resize and the way out write of them.

use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Duration;

use super::{Out, Stty, bytes, glyph, parts, scaled_replies, started};
use crate::diff::diff;
use crate::graphics::{Picture, QUERY, Sprite};
use crate::kitty::{Incoming, Kitty};
use crate::textsize::PROBE;
use crate::tty::{ENTER, LEAVE, MARK, UNMARK};
use crate::{Caps, Frame, Terminal};

/// The image id of key 0.
const ID: u32 = 1_667_462_912;
/// The answer of a terminal that shows images.
const OK: &[u8] = b"\x1b_Gi=31;OK\x1b\\";
/// The exit's command for the images.
const DROP: &str = "\x1b_Ga=d,d=R,x=1667462912,y=1667463167,q=2\x1b\\";

/// A clear picture of one picture pixel, 4 x 5 device pixels, `x` picture pixels in.
fn dot(x: i32) -> Sprite {
    let picture = Arc::new(Picture {
        width: 1,
        height: 1,
        rgba: vec![0; 4],
    });
    Sprite {
        key: (1, 0),
        picture,
        x,
        y: 0,
        z: 1,
        clip: None,
    }
}

/// Tells `kitty` it has 80 x 40 cells, `pixels` being its height and width.
fn report(kitty: &mut Kitty, tx: &Sender<Incoming>, pixels: &str) {
    bytes(tx, format!("\x1b[48;40;80;{pixels}t").as_bytes());
    assert_eq!(kitty.poll_input(Duration::from_millis(200)).len(), 1);
}

/// A terminal that shows images, in cells of 8 x 20 pixels.
fn ready() -> (Kitty, Out, Sender<Incoming>) {
    let (mut kitty, out, tx) = started();
    bytes(&tx, OK);
    report(&mut kitty, &tx, "800;640");
    (kitty, out, tx)
}

fn upload_and_place(col: u32) -> String {
    format!(
        "\x1b_Ga=t,f=32,o=z,s=4,v=5,i={ID},q=2,m=0;eAFjYGBgQMbofHQ+Oh+dDwAAUAAB\x1b\\\x1b[1;{col}H\
         \x1b_Ga=p,i={ID},p=1,X=0,Y=0,z=1,C=1,q=2\x1b\\"
    )
}

/// The whole repaint of `frame` with `commands` inside its synchronized update.
fn repaint(frame: &Frame, commands: &str) -> Vec<u8> {
    let mut want = Vec::new();
    diff(None, frame, Caps { text_scale: true }, &mut want);
    want.truncate(want.len() - b"\x1b[?2026l".len());
    want.extend_from_slice(commands.as_bytes());
    want.extend_from_slice(b"\x1b[?2026l");
    want
}

fn shown(kitty: &mut Kitty, out: &Out, frame: &Frame) -> Vec<u8> {
    out.bytes.lock().unwrap().clear();
    kitty.present(frame).unwrap();
    out.bytes()
}

#[test]
fn the_cell_is_the_window_in_pixels_over_its_cells_rounded_down() {
    let (mut kitty, _out, tx) = started();
    assert_eq!(kitty.cell_pixels(), None);
    report(&mut kitty, &tx, "800;640");
    assert_eq!(kitty.cell_pixels(), None, "the query was not answered");
    bytes(&tx, OK);
    assert_eq!(kitty.poll_input(Duration::from_millis(100)), vec![]);
    assert_eq!(kitty.cell_pixels(), Some((8, 20)));
    // 645 / 80 and 815 / 40 do not divide: the spare pixels are no cell's.
    report(&mut kitty, &tx, "815;645");
    assert_eq!(kitty.cell_pixels(), Some((8, 20)));
    for unknown in ["0;0", "800;0", "0;640", "39;640", "800;79"] {
        report(&mut kitty, &tx, unknown);
        assert_eq!(kitty.cell_pixels(), None, "{unknown}");
    }
    report(&mut kitty, &tx, "800;640");
    bytes(&tx, b"\x1b[48;40;80t");
    kitty.poll_input(Duration::from_millis(200));
    assert_eq!(kitty.cell_pixels(), None, "a report without pixels");
}

#[test]
fn a_refusal_of_the_query_is_not_an_answer() {
    let (mut kitty, _out, tx) = started();
    bytes(&tx, b"\x1b_Gi=31;ENOTSUPPORTED:no\x1b\\");
    report(&mut kitty, &tx, "800;640");
    assert_eq!(kitty.cell_pixels(), None);
}

#[test]
fn a_frame_carries_the_sprites_inside_its_update_and_a_repaint_sends_them_again() {
    let (mut kitty, out, tx) = ready();
    let mut frame = Frame::new(80, 40, glyph('~'));
    kitty.set_sprites(vec![dot(4)]);
    let whole = repaint(&frame, &upload_and_place(3));
    assert_eq!(shown(&mut kitty, &out, &frame), whole);
    // Nothing moved: nothing is written.
    assert_eq!(shown(&mut kitty, &out, &frame), b"");
    // A sprite alone moved: an update of its own.
    kitty.set_sprites(vec![dot(6)]);
    let put = |col| format!("\x1b[1;{col}H\x1b_Ga=p,i={ID},p=1,X=0,Y=0,z=1,C=1,q=2\x1b\\");
    let want = format!("\x1b[?2026h{}\x1b[?2026l", put(4));
    assert_eq!(shown(&mut kitty, &out, &frame), want.as_bytes());
    assert_eq!(kitty.last_present().bytes, want.len() as u64);
    // A cell changed too: the commands go inside the frame's update.
    let before = frame.clone();
    frame.set(0, 0, glyph('x'));
    kitty.set_sprites(vec![dot(4)]);
    let mut cells = Vec::new();
    diff(Some(&before), &frame, kitty.caps(), &mut cells);
    let cells = String::from_utf8(cells).unwrap();
    let want = cells.replace("\x1b[?2026l", &format!("{}\x1b[?2026l", put(3)));
    assert_eq!(shown(&mut kitty, &out, &frame), want.as_bytes());
    // The window reports a size: the screen is erased and the image sent again.
    report(&mut kitty, &tx, "800;640");
    let whole = repaint(&frame, &upload_and_place(3));
    assert_eq!(shown(&mut kitty, &out, &frame), whole);
}

#[test]
fn a_frame_of_named_cells_carries_the_sprites_too() {
    let (mut kitty, out, _tx) = ready();
    let frame = Frame::new(80, 40, glyph('~'));
    kitty.present(&frame).unwrap();
    out.bytes.lock().unwrap().clear();
    kitty.set_sprites(vec![dot(0)]);
    kitty.present_touched(&frame, &[]).unwrap();
    let want = format!("\x1b[?2026h{}\x1b[?2026l", upload_and_place(1));
    assert_eq!(out.bytes(), want.as_bytes());
}

#[test]
fn without_an_answer_or_a_cell_size_no_graphics_command_is_written() {
    for answered in [false, true] {
        let (mut kitty, out, tx) = started();
        if answered {
            bytes(&tx, OK);
            kitty.poll_input(Duration::from_millis(100));
        } else {
            report(&mut kitty, &tx, "800;640");
        }
        let frame = Frame::new(80, 40, glyph('~'));
        kitty.set_sprites(vec![dot(0)]);
        let mut want = Vec::new();
        diff(None, &frame, kitty.caps(), &mut want);
        assert_eq!(shown(&mut kitty, &out, &frame), want, "{answered}");
        out.bytes.lock().unwrap().clear();
        drop(kitty);
        assert_eq!(out.bytes(), [LEAVE, UNMARK].concat());
    }
}

#[test]
fn an_answer_during_the_probe_counts() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, tx) = parts(&out, &stty);
    bytes(&tx, OK);
    bytes(&tx, b"\x1b[48;24;80;480;800t");
    scaled_replies(&tx);
    let kitty = Kitty::start(parts).unwrap();
    assert_eq!(kitty.cell_pixels(), Some((10, 20)));
    assert_eq!(out.bytes(), [ENTER, MARK, QUERY, PROBE].concat());
}

#[test]
fn the_way_out_deletes_the_images_before_it_leaves_the_screen() {
    let (mut kitty, out, _tx) = ready();
    kitty.set_sprites(vec![dot(0)]);
    kitty.present(&Frame::new(80, 40, glyph('~'))).unwrap();
    out.bytes.lock().unwrap().clear();
    drop(kitty);
    assert_eq!(out.bytes(), [DROP.as_bytes(), LEAVE, UNMARK].concat());
}
