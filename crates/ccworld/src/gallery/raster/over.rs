//! Lays a composer's pictures over the pixels of its frame, as a terminal that shows pictures
//! over its cells lays them, so the gallery shows what such a terminal shows.
//!
//! Must not know: escape sequences, or what a picture shows.

use ccworld_term::{Frame, Sprite};

use super::super::{Rgb, RgbFrame};
use super::raster;
use crate::ui::compose::Composer;

/// [`raster`] of the `frame` `composer` has just composed, with its pictures laid over the
/// cells as the terminal lays them: each enlarged to the cells' size, the lowest in the stack
/// first, and only in the cells it is given.
pub(in crate::gallery) fn composed(
    composer: &mut Composer,
    frame: &Frame,
    cell_w: u16,
    cell_h: u16,
) -> RgbFrame {
    let mut out = raster(frame, cell_w, cell_h);
    let mut sprites = composer.sprites();
    sprites.sort_by_key(|sprite| sprite.z);
    for sprite in &sprites {
        overlay(&mut out, sprite, (cell_w, cell_h));
    }
    out
}

/// Blends the picture of `sprite` over `out`, whose cells are `cell` pixels, leaving out what
/// falls outside it or outside the sprite's own cells.
pub(in crate::gallery) fn overlay(out: &mut RgbFrame, sprite: &Sprite, cell: (u16, u16)) {
    let (cw, ch) = (i32::from(cell.0), i32::from(cell.1));
    // Two picture pixels across a cell and four down, as the terminal's adapter places them.
    let (left, top) = ((sprite.x * cw).div_euclid(2), (sprite.y * ch).div_euclid(4));
    let (wide, high) = (i32::from(out.width), i32::from(out.height));
    let shown = sprite
        .clip
        .map_or((0, 0, wide, high), |(col, row, cols, rows)| {
            let (x, y) = (i32::from(col) * cw, i32::from(row) * ch);
            (x, y, x + i32::from(cols) * cw, y + i32::from(rows) * ch)
        });
    let inside = |x: i32, y: i32| {
        (shown.0.max(0)..shown.2.min(wide)).contains(&x)
            && (shown.1.max(0)..shown.3.min(high)).contains(&y)
    };
    let mut row = top;
    sprite.picture.rows(cell, &mut |line, times| {
        for _ in 0..times {
            for (col, px) in (left..).zip(line.as_chunks::<4>().0) {
                let at = usize::try_from(row * wide + col).ok();
                let under = at.filter(|_| inside(col, row));
                if let Some(under) = under.and_then(|at| out.px.get_mut(at)) {
                    *under = blend(*px, *under);
                }
            }
            row += 1;
        }
    });
}

/// The pixel `over`, red, green, blue and alpha, on `under`.
fn blend(over: [u8; 4], under: Rgb) -> Rgb {
    let a = u16::from(over[3]);
    let mix = |over: u8, under: u8| {
        let sum = u16::from(over) * a + u16::from(under) * (255 - a);
        u8::try_from((sum + 127) / 255).unwrap_or(u8::MAX)
    };
    Rgb::new(
        mix(over[0], under.r),
        mix(over[1], under.g),
        mix(over[2], under.b),
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ccworld_term::{Picture, Sprite};

    use super::super::super::{Rgb, RgbFrame};
    use super::{blend, overlay};

    const UNDER: Rgb = Rgb::new(0, 0, 90);

    fn frame(width: u16, height: u16) -> RgbFrame {
        RgbFrame {
            width,
            height,
            px: vec![UNDER; usize::from(width) * usize::from(height)],
        }
    }

    /// A sprite of two picture pixels side by side, solid red and half green, at `(x, y)`.
    fn pair(x: i32, y: i32, clip: Option<(u16, u16, u16, u16)>) -> Sprite {
        Sprite {
            key: (1, 0),
            picture: Arc::new(Picture {
                width: 2,
                height: 1,
                rgba: vec![200, 0, 0, 255, 0, 200, 0, 128],
            }),
            x,
            y,
            z: 1,
            clip,
        }
    }

    /// `f` as a char a pixel: `R` red, `g` the green over the ground, `.` the ground.
    fn rows(f: &RgbFrame) -> Vec<String> {
        let name = |p: &Rgb| match (p.r, p.g) {
            (200, 0) => 'R',
            (0, 0) => '.',
            _ => 'g',
        };
        f.px.chunks(usize::from(f.width))
            .map(|row| row.iter().map(name).collect())
            .collect()
    }

    #[test]
    fn a_pixel_is_blended_by_its_alpha() {
        assert_eq!(blend([200, 100, 50, 255], UNDER), Rgb::new(200, 100, 50));
        assert_eq!(blend([200, 100, 50, 0], UNDER), UNDER);
        assert_eq!(blend([200, 100, 0, 128], UNDER), Rgb::new(100, 50, 45));
        assert_eq!(
            blend([255, 255, 255, 1], Rgb::new(0, 0, 0)),
            Rgb::new(1, 1, 1)
        );
    }

    #[test]
    fn a_picture_pixel_is_half_a_cell_across_and_a_quarter_of_one_down() {
        // Cells of 4 x 8: a picture pixel is 2 x 2, and picture (1, 1) is device (2, 2).
        let mut f = frame(8, 6);
        overlay(&mut f, &pair(1, 1, None), (4, 8));
        assert_eq!(
            rows(&f),
            [
                "........", "........", "..RRgg..", "..RRgg..", "........", "........"
            ]
        );
        assert_eq!(f.px[2 * 8 + 4], Rgb::new(0, 100, 45));
        // Cells of 3 x 4: one and a half across, so the first pixel gets two and the next one.
        let mut odd = frame(6, 3);
        overlay(&mut odd, &pair(0, 1, None), (3, 4));
        assert_eq!(rows(&odd), ["......", "RRg...", "......"]);
    }

    #[test]
    fn what_falls_outside_the_frame_or_the_sprites_cells_is_left_out() {
        let mut f = frame(8, 6);
        overlay(&mut f, &pair(-1, 2, None), (4, 8));
        overlay(&mut f, &pair(3, -1, None), (4, 8));
        overlay(&mut f, &pair(3, 2, None), (4, 8));
        assert_eq!(
            rows(&f),
            [
                "........", "........", "........", "........", "gg....RR", "gg....RR"
            ]
        );
        // Shown in the second cell only: columns 4 to 7 of rows 0 to 7.
        let mut cut = frame(8, 10);
        overlay(&mut cut, &pair(1, 3, Some((1, 0, 1, 1))), (4, 8));
        assert_eq!(rows(&cut)[6..8], ["....gg..", "....gg.."]);
        let mut first = frame(8, 10);
        overlay(&mut first, &pair(1, 3, Some((0, 0, 1, 1))), (4, 8));
        assert_eq!(rows(&first)[6..8], ["..RR....", "..RR...."]);
        // Rows 8 and 9 are the second row of cells.
        let mut low = frame(8, 10);
        overlay(&mut low, &pair(1, 4, Some((0, 1, 2, 1))), (4, 8));
        assert_eq!(rows(&low)[7..], ["........", "..RRgg..", "..RRgg.."]);
        let mut none = frame(8, 10);
        overlay(&mut none, &pair(1, 3, Some((0, 1, 2, 1))), (4, 8));
        overlay(&mut none, &pair(1, 4, Some((0, 0, 2, 1))), (4, 8));
        assert!(none.px.iter().all(|&p| p == UNDER));
    }
}
