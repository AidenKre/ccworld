//! Where one walk key goes on the picture: the ship it points at, judged only from where each
//! ship is drawn (docs/decisions/0095).
//!
//! Must not know: sessions, files, terminal bytes, slots, rows or areas of the layout.

use super::Dir;

#[cfg(test)]
mod tests;

/// How many times as far across as along a ship may lie and still be one a key points at.
const ACROSS_PER_ALONG: i64 = 2;

/// How far `to` lies from `from` along `dir`, and how far across it.
fn offset(from: (i32, i32), to: (i32, i32), dir: Dir) -> (i64, i64) {
    let (ux, uy) = dir.unit();
    let dx = i64::from(to.0) - i64::from(from.0);
    let dy = i64::from(to.1) - i64::from(from.1);
    (dx * ux + dy * uy, (dx * uy - dy * ux).abs())
}

/// Whether `to` lies the way `dir` points from `from`: further along it, and at most
/// [`ACROSS_PER_ALONG`] times as far across as along (about 63 degrees off it).
pub(super) fn lies(from: (i32, i32), to: (i32, i32), dir: Dir) -> bool {
    let (along, across) = offset(from, to, dir);
    along > 0 && across <= ACROSS_PER_ALONG * along
}

/// The point `dir` goes to from `points[from]`, each point the (x, y) a ship is drawn at in
/// picture pixels, y growing downward. Only the points that lie that way ([`lies`]) count at
/// first. Of those, the ones that lie more that way than sideways (within 45 degrees of `dir`)
/// come first, and only when there is none do the others. Among the ones that count, the
/// least distance along `dir` plus distance across wins; then the least across; then the lower
/// index for Right and Down, the higher for Left and Up. Points on the very spot of `from`
/// are taken in index order: Right and Down go to a later one, Left and Up to an earlier one.
/// When nothing lies that way the walk comes round from the far edge: `from` is taken to stand
/// one pixel behind the rearmost point, and of all the others the least along plus across
/// wins, so Left at the west edge lands on an eastern ship near its height. `None` only when
/// `from` is the one point or out of range.
pub fn nearest(from: usize, dir: Dir, points: &[(i32, i32)]) -> Option<usize> {
    let &at = points.get(from)?;
    let forward = matches!(dir, Dir::Right | Dir::Down);
    let order = |k: usize| {
        let k = i64::try_from(k).unwrap_or(i64::MAX);
        if forward { k } else { -k }
    };
    // `shift` moves `from` back along `dir`; 0 for the plain walk, which keeps to the ships
    // that lie that way.
    let pick = |shift: i64| {
        points
            .iter()
            .enumerate()
            .filter(|&(k, _)| k != from)
            .filter_map(|(k, &to)| {
                let (ahead, across) = offset(at, to, dir);
                let along = ahead + shift;
                let counts = if shift == 0 {
                    lies(at, to, dir)
                } else {
                    along > 0
                };
                let same_spot = to == at && (k > from) == forward;
                let cone = shift == 0 && across > along;
                (counts || same_spot).then_some(((cone, along + across, across, order(k)), k))
            })
            .min()
            .map(|(_, k)| k)
    };
    pick(0).or_else(|| {
        let back = |&to: &(i32, i32)| -offset(at, to, dir).0;
        let rear = points.iter().map(back).max()?;
        pick(rear + 1)
    })
}
