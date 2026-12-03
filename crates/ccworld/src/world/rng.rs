//! Repeatable randomness (ADR 0003): splitmix64 and `hash2`. The same seed gives the same
//! numbers on every platform, in integers only.
//!
//! The outputs are frozen: art checksums depend on every stream here, including how
//! `below`, `range`, `unit` and `uniform` map draws to numbers and how `hash2` packs its key,
//! so changing any result needs a new decision record and re-pinned checksums.
//!
//! Must not know: sessions, files, cells.

use super::fixed::{Fx, ONE};

/// The splitmix64 increment: the golden ratio in 64 bits.
const GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

/// The splitmix64 finaliser: scatters every input bit over the whole output.
fn mix(z: u64) -> u64 {
    let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A splitmix64 generator: the same seed always gives the same sequence.
#[derive(Clone, Debug)]
pub struct Rng {
    /// The counter the next output is mixed from.
    state: u64,
}

impl Rng {
    /// A generator starting from `seed`.
    pub fn new(seed: u64) -> Rng {
        Rng { state: seed }
    }

    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(GAMMA);
        mix(self.state)
    }

    /// A number in `[0, n)`; 0 when `n` is 0. Uses one draw either way.
    pub fn below(&mut self, n: u32) -> u32 {
        // The high 32 bits scaled by n, so the result is below n without a division.
        let scaled = (self.next_u64() >> 32) * u64::from(n);
        u32::try_from(scaled >> 32).unwrap_or(0)
    }

    /// A number in `[lo, hi)`; `lo` when `hi <= lo`. Uses one draw either way.
    pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
        let span = u32::try_from(i64::from(hi) - i64::from(lo)).unwrap_or(0);
        let v = i64::from(lo) + i64::from(self.below(span));
        i32::try_from(v).unwrap_or(lo)
    }

    /// A fraction in `[0, ONE)`.
    pub fn unit(&mut self) -> Fx {
        self.range(0, ONE)
    }

    /// A fixed-point number in `[lo, hi)`, in steps of 1/256; `lo` when `hi <= lo`.
    pub fn uniform(&mut self, lo: Fx, hi: Fx) -> Fx {
        self.range(lo, hi)
    }
}

/// Noise for the position `(x, y)` under `seed`, with no state: the same inputs always give
/// the same 32 bits.
pub fn hash2(seed: u64, x: i32, y: i32) -> u32 {
    let key = (u64::from(x.cast_unsigned()) << 32) | u64::from(y.cast_unsigned());
    let h = mix(seed.wrapping_add(GAMMA).wrapping_add(mix(key)));
    u32::try_from(h >> 32).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_seven_gives_the_pinned_sequence() {
        let mut rng = Rng::new(7);
        assert_eq!(rng.next_u64(), 0x63CB_E1E4_5932_0DD7);
        assert_eq!(rng.next_u64(), 0x044C_3CD7_F43C_661C);
        assert_eq!(rng.next_u64(), 0xE698_4080_BAB1_2A02);
    }

    #[test]
    fn derived_streams_are_pinned() {
        let mut rng = Rng::new(11);
        let below: Vec<u32> = (0..8).map(|_| rng.below(10)).collect();
        assert_eq!(below, [3, 2, 6, 5, 1, 5, 1, 7]);
        let mut rng = Rng::new(11);
        let range: Vec<i32> = (0..5).map(|_| rng.range(-50, 50)).collect();
        assert_eq!(range, [-19, -24, 13, 0, -34]);
        let mut rng = Rng::new(11);
        let unit: Vec<Fx> = (0..5).map(|_| rng.unit()).collect();
        assert_eq!(unit, [80, 67, 163, 129, 42]);
        let mut rng = Rng::new(11);
        let uniform: Vec<Fx> = (0..5).map(|_| rng.uniform(0, ONE)).collect();
        assert_eq!(uniform, [80, 67, 163, 129, 42]);
    }

    #[test]
    fn equal_seeds_repeat_and_different_seeds_differ() {
        let (mut a, mut b, mut c) = (Rng::new(99), Rng::new(99), Rng::new(100));
        for _ in 0..100 {
            let n = a.next_u64();
            assert_eq!(n, b.next_u64());
            assert_ne!(n, c.next_u64());
        }
    }

    #[test]
    fn below_stays_below_n() {
        let mut rng = Rng::new(1);
        for n in [1, 2, 3, 10, 1000, u32::MAX] {
            for _ in 0..1000 {
                assert!(rng.below(n) < n, "below {n}");
            }
        }
    }

    #[test]
    fn below_zero_and_one_are_zero() {
        let mut rng = Rng::new(2);
        for _ in 0..100 {
            assert_eq!(rng.below(0), 0);
            assert_eq!(rng.below(1), 0);
        }
    }

    #[test]
    fn below_ten_hits_every_value() {
        let mut rng = Rng::new(3);
        let mut seen = [0_u32; 10];
        for _ in 0..10_000 {
            let v = usize::try_from(rng.below(10)).unwrap_or(usize::MAX);
            seen[v] += 1;
        }
        // 1000 expected per value; a skewed scale would leave some far off.
        assert!(seen.iter().all(|&c| (850..1150).contains(&c)), "{seen:?}");
    }

    #[test]
    fn below_uses_one_draw_even_for_zero() {
        let (mut a, mut b) = (Rng::new(4), Rng::new(4));
        a.below(0);
        b.next_u64();
        assert_eq!(a.next_u64(), b.next_u64());
    }

    #[test]
    fn range_stays_in_lo_to_hi() {
        let mut rng = Rng::new(5);
        let (mut low, mut high) = (false, false);
        for _ in 0..1000 {
            let v = rng.range(-3, 3);
            assert!((-3..3).contains(&v), "{v}");
            low |= v == -3;
            high |= v == 2;
        }
        assert!(low && high);
        for _ in 0..1000 {
            let v = rng.range(i32::MIN, i32::MAX);
            assert!(v < i32::MAX);
        }
    }

    #[test]
    fn range_is_lo_when_hi_is_not_above() {
        let mut rng = Rng::new(6);
        for _ in 0..100 {
            assert_eq!(rng.range(5, 5), 5);
            assert_eq!(rng.range(5, 4), 5);
            assert_eq!(rng.range(i32::MAX, i32::MIN), i32::MAX);
            assert_eq!(rng.range(-7, -6), -7);
        }
    }

    #[test]
    fn unit_covers_zero_to_just_below_one() {
        let mut rng = Rng::new(8);
        let (mut zero, mut top) = (false, false);
        for _ in 0..10_000 {
            let v = rng.unit();
            assert!((0..ONE).contains(&v), "{v}");
            zero |= v == 0;
            top |= v == ONE - 1;
        }
        assert!(zero && top);
    }

    #[test]
    fn uniform_stays_in_lo_to_hi() {
        let mut rng = Rng::new(9);
        let (lo, hi) = (-ONE, 2 * ONE);
        let (mut low, mut high) = (false, false);
        for _ in 0..10_000 {
            let v = rng.uniform(lo, hi);
            assert!((lo..hi).contains(&v), "{v}");
            low |= v == lo;
            high |= v == hi - 1;
        }
        assert!(low && high);
        assert_eq!(rng.uniform(10, 10), 10);
        assert_eq!(rng.uniform(10, 3), 10);
    }

    #[test]
    fn hash2_is_pinned() {
        assert_eq!(hash2(0, 0, 0), 3_793_791_033);
        assert_eq!(hash2(7, 3, -4), 885_615_121);
        assert_eq!(hash2(42, -100, 25), 279_365_020);
    }

    #[test]
    fn hash2_tells_its_inputs_apart() {
        assert_ne!(hash2(1, 2, 3), hash2(1, 3, 2));
        assert_ne!(hash2(1, 2, 3), hash2(2, 2, 3));
        assert_ne!(hash2(1, -1, 0), hash2(1, 0, -1));
        assert_eq!(hash2(1, 2, 3), hash2(1, 2, 3));
    }
}
