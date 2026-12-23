//! A ship's sprite built once for a hull length, a look and a facing, with the copies made from
//! it (frosted, as runs, the crystal round it), so a ship that looks as it did last frame is not
//! drawn from scratch again.
//!
//! Must not know: sessions, files, cells.

use super::super::crystal::Shape;
use super::super::frost::frost_sprite;
use super::super::layer::Layer;
use super::super::ship::{Halyard, ShipLook, ShipSprite, ship_sprite_unflagged};
use super::super::sprite::Sprite;
use super::pieces::Body;

/// One ship's sprite, built for a hull length, a look and a facing.
#[derive(Debug)]
pub(super) struct Built {
    /// Hull length in pixels.
    pub(super) len: i32,
    /// The look it was built for.
    pub(super) look: ShipLook,
    /// Faces left.
    pub(super) mirror: bool,
    /// The sprite, already mirrored if the ship faces left.
    pub(super) sprite: Sprite,
    /// `sprite` as runs of one colour, which the canvas fills instead of writing each pixel.
    pub(super) layer: Layer,
    /// Lantern points on the sprite.
    pub(super) lanterns: Vec<(i32, i32)>,
    /// The hull's first and last columns on the sprite.
    pub(super) hull: (i32, i32),
    /// Where the signal flag runs on the sprite, mirrored with it.
    pub(super) halyard: Halyard,
    /// The sprite frosted by this share, kept while the share stays the same: frosting copies
    /// and rewrites every pixel, and a frozen ship's share is the same for most of its life.
    /// Kept with the runs of the frosted sprite.
    pub(super) frosted: Option<(u16, Sprite, Layer)>,
    /// The crystal round the sprite and the view scale it was made for, kept like `frosted`:
    /// a cold ship's outline never changes, and making it walks every column.
    pub(super) crystal: Option<(i32, Option<Shape>)>,
    /// The picture of the hull, while the ships are handed out as pictures.
    pub(super) body: Option<Body>,
}

impl Built {
    /// Makes [`Built::sprite_at`] hold the sprite frosted by `share`; nothing at 0.
    pub(super) fn frost(&mut self, share: u16) {
        if share > 0 && self.frosted.as_ref().is_none_or(|(s, ..)| *s != share) {
            let mut sprite = self.sprite.clone();
            frost_sprite(&mut sprite, share, self.len);
            let layer = layer_of(&sprite);
            self.frosted = Some((share, sprite, layer));
        }
    }

    /// Makes [`Built::crystal`] hold the crystal round the sprite on a view of scale `k`, made the
    /// first time it is asked for.
    pub(super) fn grow_crystal(&mut self, k: i32) {
        if self.crystal.as_ref().is_none_or(|(at, _)| *at != k) {
            self.crystal = Some((k, Shape::around(&self.sprite, (0, 0), k)));
        }
    }

    /// The crystal [`Built::grow_crystal`] made last; `None` when the sprite has none.
    pub(super) fn crystal(&self) -> Option<&Shape> {
        self.crystal.as_ref().and_then(|(_, shape)| shape.as_ref())
    }

    /// The sprite to draw at frost `share`, which [`Built::frost`] must have been given.
    pub(super) fn sprite_at(&self, share: u16) -> &Sprite {
        match &self.frosted {
            Some((s, frosted, _)) if share > 0 && *s == share => frosted,
            _ => &self.sprite,
        }
    }

    /// The runs of [`Built::sprite_at`] at the same `share`.
    pub(super) fn layer_at(&self, share: u16) -> &Layer {
        match &self.frosted {
            Some((s, _, frosted)) if share > 0 && *s == share => frosted,
            _ => &self.layer,
        }
    }

    /// Builds the sprite of `look` with a hull `len` pixels long. The signal flag is left off
    /// it: the flag moves every few ticks and is drawn over the sprite, so the sprite can be
    /// kept.
    pub(super) fn new(len: i32, mirror: bool, look: ShipLook) -> Built {
        let made = ship_sprite_unflagged(len, &look);
        let mut halyard = made.halyard;
        let (sprite, lanterns) = oriented(made, mirror);
        let (tw, th) = (sprite.width(), sprite.height());
        if mirror {
            halyard.x = tw - 1 - halyard.x;
        }
        // The hull is what touches the water: the two bottom rows.
        let solid = |tx: i32| sprite.get(tx, th - 1).or(sprite.get(tx, th - 2)).is_some();
        let hull: Vec<i32> = (0..tw).filter(|&tx| solid(tx)).collect();
        Built {
            len,
            look,
            mirror,
            hull: (
                hull.first().copied().unwrap_or(0),
                hull.last().copied().unwrap_or(tw - 1),
            ),
            layer: layer_of(&sprite),
            sprite,
            lanterns,
            halyard,
            frosted: None,
            crystal: None,
            body: None,
        }
    }
}

/// The runs of one colour that make up `sprite`.
pub(super) fn layer_of(sprite: &Sprite) -> Layer {
    Layer::from_pixels(sprite.pixels().iter().copied(), sprite.width())
}

/// The sprite flipped, with its lantern points, when `mirror`.
fn oriented(s: ShipSprite, mirror: bool) -> (Sprite, Vec<(i32, i32)>) {
    if !mirror {
        return (s.sprite, s.lanterns);
    }
    let w = s.sprite.width();
    let lanterns = s.lanterns.iter().map(|&(x, y)| (w - 1 - x, y)).collect();
    (s.sprite.flip_h(), lanterns)
}
