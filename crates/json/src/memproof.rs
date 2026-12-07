//! Throwaway proof for the CI memory cap on mutation testing: two functions whose mutants
//! allocate without bound. Never merged.
//!
//! Must not know: anything else in the crate.

/// A vector of `n` zeros, pushed one at a time.
#[must_use]
pub fn zeros(n: usize) -> Vec<u64> {
    let mut v = Vec::new();
    let mut i = n;
    while i > 0 {
        v.push(0);
        i -= 1;
    }
    v
}

/// A 12 KiB page of ones.
#[must_use]
pub fn page() -> Vec<u8> {
    let n = 3 << 22 >> 10;
    vec![1; n]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeros_has_n_zeros() {
        assert_eq!(zeros(3), vec![0, 0, 0]);
        assert_eq!(zeros(0), Vec::<u64>::new());
    }

    #[test]
    fn page_is_12_kib_of_ones() {
        let p = page();
        assert_eq!(p.len(), 12 * 1024);
        assert!(p.iter().all(|&b| b == 1));
    }
}
