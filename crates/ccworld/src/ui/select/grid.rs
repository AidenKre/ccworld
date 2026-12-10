//! Where one walk key goes on the picture: the ship it points at, judged only from where each
//! ship is drawn (docs/decisions/0095).
//!
//! Must not know: sessions, files, terminal bytes, slots, rows or areas of the layout.

use super::Dir;

#[cfg(test)]
mod tests;

/// The point `dir` goes to from `points[from]`, each point the (x, y) a ship is drawn at in
/// picture pixels, y growing downward. A point lies that way when it is further along `dir`.
/// Of those, the points that lie more that way than sideways (within 45 degrees of `dir`) come
/// first, and only when there is none do the others count. Among the ones that count, the
/// least distance along `dir` plus distance across wins; then the least across; then the lower
/// index for Right and Down, the higher for Left and Up. Points on the very spot of `from`
/// are taken in index order: Right and Down go to a later one, Left and Up to an earlier one.
/// `None` when nothing lies that way, or `from` is out of range: the walk never goes round.
pub fn nearest(from: usize, dir: Dir, points: &[(i32, i32)]) -> Option<usize> {
    let &(x, y) = points.get(from)?;
    let (ux, uy) = dir.unit();
    let forward = matches!(dir, Dir::Right | Dir::Down);
    let order = |k: usize| {
        let k = i64::try_from(k).unwrap_or(i64::MAX);
        if forward { k } else { -k }
    };
    points
        .iter()
        .enumerate()
        .filter(|&(k, _)| k != from)
        .filter_map(|(k, &(px, py))| {
            let (dx, dy) = (i64::from(px) - i64::from(x), i64::from(py) - i64::from(y));
            let along = dx * ux + dy * uy;
            let across = (dx * uy - dy * ux).abs();
            let same_spot = dx == 0 && dy == 0 && (k > from) == forward;
            (along > 0 || same_spot)
                .then_some(((across > along, along + across, across, order(k)), k))
        })
        .min()
        .map(|(_, k)| k)
}
