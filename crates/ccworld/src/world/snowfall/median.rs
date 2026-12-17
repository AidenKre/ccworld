//! The middle of a flake's five offsets, found by a fixed network of compares instead of a sort:
//! every in-air flake takes one on every walk, some 30,000 a second.
//!
//! Must not know: what the offsets are of.

/// The median of `p`: what `p[2]` is once `p` is sorted. The network is the seven compare-and-swap
/// steps (0,1) (3,4) (0,3) (1,4) (1,2) (2,3) (1,2), keeping only the values a later step reads.
pub(super) fn of_five(p: [i8; 5]) -> i8 {
    let [p0, p1, p2, p3, p4] = p;
    let (lo01, hi01) = (p0.min(p1), p0.max(p1));
    let (lo34, hi34) = (p3.min(p4), p3.max(p4));
    let hi_of_lows = lo01.max(lo34);
    let lo_of_highs = hi01.min(hi34);
    let (low, mid) = (lo_of_highs.min(p2), lo_of_highs.max(p2));
    low.max(mid.min(hi_of_lows))
}

#[cfg(test)]
mod tests {
    use super::of_five;

    fn by_sort(mut p: [i8; 5]) -> i8 {
        p.sort_unstable();
        p[2]
    }

    #[test]
    fn the_network_selects_the_middle_of_every_zero_one_input() {
        // A network of compares that is right for every input of zeros and ones is right for
        // every input of any ordered values (the 0-1 principle: each compare commutes with
        // turning values into 0 or 1 by a threshold).
        for bits in 0..32_u8 {
            let p: [i8; 5] = std::array::from_fn(|i| i8::from(bits >> i & 1 == 1));
            assert_eq!(of_five(p), by_sort(p), "{bits:05b}");
        }
    }

    #[test]
    fn it_equals_the_sort_on_every_small_and_extreme_input() {
        let values = [i8::MIN, -100, -3, -2, -1, 0, 1, 2, 3, 77, i8::MAX];
        let n = values.len();
        for k in 0..n.pow(5) {
            let p: [i8; 5] =
                std::array::from_fn(|i| values[k / n.pow(u32::try_from(i).unwrap()) % n]);
            assert_eq!(of_five(p), by_sort(p), "{p:?}");
        }
    }

    #[test]
    fn it_equals_the_sort_on_random_inputs() {
        let mut state = 0x2545_F491_4F6C_DD1D_u64;
        for _ in 0..200_000 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let p: [i8; 5] = std::array::from_fn(|i| state.to_le_bytes()[i].cast_signed());
            assert_eq!(of_five(p), by_sort(p), "{p:?}");
        }
    }
}
