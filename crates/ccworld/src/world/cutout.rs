//! A drawing cut out of its ground, as a picture to place over the cells: what the drawing
//! functions paint is painted over black and over white, and the difference between the two
//! tells how much of each pixel is the drawing's (docs/decisions/0180, 0183). So a picture is
//! made by the same functions that paint the cells, and holds their pixels.
//!
//! Must not know: what is drawn, where a picture is placed, how it reaches the screen.

use ccworld_term::{Picture, Rgb};

use super::canvas::Canvas;

#[cfg(test)]
mod tests;

/// A rectangle of picture pixels: left, top, width and height.
pub type Box2 = (i32, i32, i32, i32);

/// The red, green, blue and alpha that over black give `dark` and over white `light`. Light
/// that was added, not blended, comes out as its own colour at the strength of its brightest
/// channel.
pub fn pixel(dark: Rgb, light: Rgb) -> [u8; 4] {
    let gap = |w: u8, b: u8| w.saturating_sub(b);
    let least = gap(light.r, dark.r)
        .min(gap(light.g, dark.g))
        .min(gap(light.b, dark.b));
    let alpha = u8::MAX - least;
    let plain = |v: u8| {
        let v = u32::from(v) * 255 / u32::from(alpha.max(1));
        u8::try_from(v).unwrap_or(u8::MAX)
    };
    [plain(dark.r), plain(dark.g), plain(dark.b), alpha]
}

/// What `paint` draws on a canvas of `size`, over black and over white.
pub fn grounds(size: (i32, i32), paint: &dyn Fn(&mut Canvas)) -> (Canvas, Canvas) {
    let on = |ground: Rgb| {
        let mut c = Canvas::new(size.0, size.1);
        c.rect((0, 0), (size.0 - 1, size.1 - 1), ground, 256);
        paint(&mut c);
        c
    };
    (on(Rgb::new(0, 0, 0)), on(Rgb::new(255, 255, 255)))
}

/// The box of the pixels of `grounds` that hold anything of the drawing; `None` when none does.
pub fn painted((dark, light): &(Canvas, Canvas)) -> Option<Box2> {
    let (w, h) = (dark.width(), dark.height());
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, -1, -1);
    for (i, (&b, &l)) in dark.pixels().iter().zip(light.pixels()).enumerate() {
        if pixel(b, l)[3] > 0 {
            let at = i32::try_from(i).unwrap_or(0);
            let (x, y) = (at % w.max(1), at / w.max(1));
            (x0, y0) = (x0.min(x), y0.min(y));
            (x1, y1) = (x1.max(x), y1.max(y));
        }
    }
    (x1 >= x0).then_some((x0, y0, x1 - x0 + 1, y1 - y0 + 1))
}

/// The pixels of `grounds` inside `area` as a picture; what of it lies past them is clear.
pub fn cut((dark, light): &(Canvas, Canvas), area: Box2) -> Picture {
    let (left, top, wide, high) = area;
    let side = |v: i32| u16::try_from(v).unwrap_or(0);
    let mut rgba = Vec::with_capacity(usize::from(side(wide)) * usize::from(side(high)) * 4);
    for row in top..top + high {
        for column in left..left + wide {
            // Past the canvases nothing was painted: black over black, white over white.
            let on_black = dark.get(column, row).unwrap_or_default();
            let on_white = light.get(column, row).unwrap_or(Rgb::new(255, 255, 255));
            rgba.extend(pixel(on_black, on_white));
        }
    }
    Picture {
        width: side(wide),
        height: side(high),
        rgba,
    }
}

/// What `paint` draws on a canvas of `size`, cut to the box of what it painted: the picture,
/// and where its top left lies on that canvas. `None` when it painted nothing.
pub fn cutout(size: (i32, i32), paint: &dyn Fn(&mut Canvas)) -> Option<(Picture, (i32, i32))> {
    let both = grounds(size, paint);
    let area = painted(&both)?;
    Some((cut(&both, area), (area.0, area.1)))
}
