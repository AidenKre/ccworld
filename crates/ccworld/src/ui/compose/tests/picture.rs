//! Checks of a composed frame against the picture a scene paints, with the bar and panel
//! darkened and, where there is one, the selection marker painted over it.

use super::*;

/// Whether every cell of the 136 x 40 frame `f` is the picture of a scene painted with
/// `spotlight`, the bar and the panel darkened: a cell is that picture's cell, or a text cell
/// on the picture's text backing.
pub(super) fn shows_picture(f: &Frame, placed: &[Placed], spotlight: Option<usize>) -> bool {
    let sprites: Vec<_> = placed.iter().map(|p| p.draw.clone()).collect();
    shows_scene(f, &sprites, T0, spotlight)
}

/// `shows_picture` for the ships `sprites` at `t_ms`.
pub(super) fn shows_scene(
    f: &Frame,
    sprites: &[ShipDraw],
    t_ms: u64,
    spotlight: Option<usize>,
) -> bool {
    shows_scene_after(&[], f, sprites, t_ms, spotlight)
}

/// `shows_scene` for a scene that has painted the frames of `history` first, each a list of
/// ships and a time: a flag that appeared on a ship in the picture is still running up its
/// halyard, and only a scene that saw the ship without it draws that.
pub(super) fn shows_scene_after(
    history: &[(&[ShipDraw], u64)],
    f: &Frame,
    sprites: &[ShipDraw],
    t_ms: u64,
    spotlight: Option<usize>,
) -> bool {
    shows_scene_marked(history, f, sprites, (t_ms, spotlight), None)
}

/// `shows_picture` with the brackets of `marker` painted on the picture, in the colour of the
/// animation clock at `T0`.
pub(super) fn shows_marked(
    f: &Frame,
    placed: &[Placed],
    spotlight: Option<usize>,
    marker: Marker,
) -> bool {
    let sprites: Vec<_> = placed.iter().map(|p| p.draw.clone()).collect();
    shows_scene_marked(&[], f, &sprites, (T0, spotlight), Some(marker))
}

/// `shows_scene_after` for a picture that has the brackets of `marker` painted over it.
pub(super) fn shows_scene_marked(
    history: &[(&[ShipDraw], u64)],
    f: &Frame,
    sprites: &[ShipDraw],
    (t_ms, spotlight): (u64, Option<usize>),
    marker: Option<Marker>,
) -> bool {
    let mut scene = Scene::new(1);
    for &(ships, t_ms) in history {
        scene.paint(&SceneInput {
            t_ms,
            ships,
            spotlight,
            alarm: false,
            ice: 0,
        });
    }
    let (canvas, _) = scene.paint(&SceneInput {
        t_ms,
        ships: sprites,
        spotlight,
        alarm: false,
        ice: 0,
    });
    let shade = Rgb::new(8, 10, 16);
    canvas.rect((0, 0), (271, 3), shade, 184);
    canvas.rect((0, 148), (271, 159), shade, 220);
    if let Some(m) = marker {
        let phase = crate::ui::marker::phase(t_ms);
        m.paint(canvas, phase);
        m.settle(canvas, phase, (2, 4));
    }
    let mut expect = blank(136, 40);
    encode(canvas, &mut expect, 0, 0);
    (0..40).all(|row| {
        (0..136).all(|col| {
            let got = f.get(col, row);
            shown(got) == shown(expect.get(col, row))
                || matches!(got, Some(Cell::Glyph { style, .. })
                    if style.bg == text_backing(canvas, col, row))
        })
    })
}

/// The 8 colours an octant cell shows, `None` for any other cell. A composer that drew
/// earlier frames may draw a cell as its glyph's complement with the colours exchanged, or a
/// space in another foreground: the same picture as a fresh encode.
pub(super) fn shown(cell: Option<Cell>) -> Option<[Rgb; 8]> {
    let Some(Cell::Glyph { ch, style }) = cell else {
        return None;
    };
    let ink = (0..=255u8).find(|&p| octant_char(p) == (ch, false))?;
    Some(std::array::from_fn(|i| {
        if ink >> i & 1 == 1 {
            style.fg
        } else {
            style.bg
        }
    }))
}
