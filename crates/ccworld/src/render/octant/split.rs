//! Splits the 8 pixels of an octant cell into two colour groups.
//!
//! Runs for every cell that is drawn, so it works on the three channels as separate arrays of
//! 8, where the compiler can use vector instructions, and it never divides.
//!
//! Must not know: the canvas, the frame, or what the glyph for a pattern looks like.

use ccworld_term::Rgb;

/// Rounds of regrouping in `two_colours`; the groups of a 2 x 4 cell rarely move after two.
pub(super) const ROUNDS: usize = 3;

/// `ceil(65536 / n)` for the group sizes `n` of 1 to 8, and 1 for an empty group. Multiplying
/// by it and shifting right by 16 gives the same quotient as dividing by `n` for every sum a
/// group of that size can have (a test runs through all of them); the dearer division is the
/// reason for the table. An empty group has the sum 0, so it comes out as black.
const RECIP: [u32; 9] = [1, 65536, 32768, 21846, 16384, 13108, 10923, 9363, 8192];

/// The rounded mean of `n` values that add up to `sum`; 0 when `n` is 0.
pub(super) fn rounded_mean(sum: u32, n: u32) -> u8 {
    u8::try_from(((sum + n / 2) * RECIP[n as usize]) >> 16).unwrap_or(u8::MAX)
}

/// The 8 pixels of a cell as one array per channel.
struct Planes {
    /// Red of each pixel.
    r: [u8; 8],
    /// Green of each pixel.
    g: [u8; 8],
    /// Blue of each pixel.
    b: [u8; 8],
}

impl Planes {
    fn new(px: &[Rgb; 8]) -> Self {
        Planes {
            r: std::array::from_fn(|i| px[i].r),
            g: std::array::from_fn(|i| px[i].g),
            b: std::array::from_fn(|i| px[i].b),
        }
    }

    fn at(&self, i: usize) -> [u8; 3] {
        [self.r[i], self.g[i], self.b[i]]
    }

    /// Brightness of each pixel in thousandths, with the Rec. 601 weights.
    fn luma(&self) -> [u32; 8] {
        std::array::from_fn(|i| {
            299 * u32::from(self.r[i]) + 587 * u32::from(self.g[i]) + 114 * u32::from(self.b[i])
        })
    }

    /// Squared distance from each pixel to `c`.
    fn dist(&self, c: [u8; 3]) -> [u32; 8] {
        std::array::from_fn(|i| {
            let d = |x: u8, y: u8| u32::from(x.abs_diff(y)).pow(2);
            d(self.r[i], c[0]) + d(self.g[i], c[1]) + d(self.b[i], c[2])
        })
    }

    /// The sum of each channel over all 8 pixels.
    fn totals(&self) -> [u32; 3] {
        let sum = |v: &[u8; 8]| v.iter().map(|&x| u32::from(x)).sum::<u32>();
        [sum(&self.r), sum(&self.g), sum(&self.b)]
    }

    /// The sum of each channel over the pixels whose bit in `bits` is set. A mask, not a
    /// branch: which pixels are in is not predictable.
    fn sums_in(&self, bits: u8) -> [u32; 3] {
        let mut s = [0u32; 3];
        for i in 0..8 {
            let mask = u32::from(bits >> i & 1).wrapping_neg();
            s[0] += u32::from(self.r[i]) & mask;
            s[1] += u32::from(self.g[i]) & mask;
            s[2] += u32::from(self.b[i]) & mask;
        }
        s
    }
}

/// The pixel `lo` (the first one of least brightness) and `hi` (the last one farthest from it),
/// or `None` when no pixel differs from `lo`. A pixel's number rides in the low 3 bits of its
/// key so that one `min` or `max` over the keys settles the ties the way the scan would.
fn extremes(p: &Planes) -> Option<([u8; 3], [u8; 3])> {
    let key = |mut v: [u32; 8]| {
        for (i, x) in (0u32..).zip(v.iter_mut()) {
            *x = *x * 8 + i;
        }
        v
    };
    let first_darkest = key(p.luma()).into_iter().min().unwrap_or(0);
    let lo = p.at((first_darkest & 7) as usize);
    let last_farthest = key(p.dist(lo)).into_iter().max().unwrap_or(0);
    // A distance of 0 is the pixel's own colour: the whole cell is one colour.
    (last_farthest >> 3 != 0).then(|| (lo, p.at((last_farthest & 7) as usize)))
}

/// Splits a cell's 8 pixels into two colour groups: (pattern, fg, bg), where bit i of the
/// pattern is set when pixel i belongs to fg, the group of the pixel farthest from the darkest
/// one, and each colour is its group's rounded mean. A cell of one colour gives (0, c, c).
pub fn two_colours(px: &[Rgb; 8]) -> (u8, Rgb, Rgb) {
    let p = Planes::new(px);
    let Some((mut lo, mut hi)) = extremes(&p) else {
        let c = px[0];
        return (0, c, c);
    };
    let rgb = |c: [u8; 3]| Rgb::new(c[0], c[1], c[2]);
    // The low group's sum is the total less the high group's, which saves a second pass.
    let mut total = [0; 3];
    let mut bits = 0;
    for round in 0..ROUNDS {
        let (from_hi, from_lo) = (p.dist(hi), p.dist(lo));
        let next = (0..8).fold(0u8, |acc, i| acc | u8::from(from_hi[i] < from_lo[i]) << i);
        // The means depend only on the groups, so once they repeat every later round would too.
        if next == bits {
            break;
        }
        bits = next;
        // The first mask always holds `hi`'s own pixel, so the stop above cannot skip this and
        // leave `total` unset. If every pixel is `lo` or `hi`, the mask is the `hi` pixels, each
        // group's mean is its own value, and the next round would stop on the same mask.
        if round == 0 {
            if (0..8).fold(0, |far, i| far | from_hi[i].min(from_lo[i])) == 0 {
                return (bits, rgb(hi), rgb(lo));
            }
            total = p.totals();
        }
        let n = bits.count_ones();
        let sum_hi = p.sums_in(bits);
        for c in 0..3 {
            hi[c] = rounded_mean(sum_hi[c], n);
            lo[c] = rounded_mean(total[c] - sum_hi[c], 8 - n);
        }
    }
    (bits, rgb(hi), rgb(lo))
}
