//! The arrays of numbers the history file holds: one of a set length, and the order of the four
//! token kinds in them.
//!
//! Must not know: which member an array is, what the numbers are for.

use ccworld_json::Value;

use crate::tokens::Counts;

/// The numbers of an array that holds exactly `N` whole numbers; `None` for any other.
pub(super) fn fixed<const N: usize>(items: &[Value]) -> Option<[u64; N]> {
    if items.len() != N {
        return None;
    }
    let mut numbers = [0; N];
    for (number, item) in numbers.iter_mut().zip(items) {
        *number = item.as_u64()?;
    }
    Some(numbers)
}

/// The four kinds of `c` in the order the file holds them.
pub(super) fn kind_numbers(c: &Counts) -> [u64; 4] {
    [c.input, c.cache_write, c.cache_read, c.output]
}

/// The counts of four numbers in the order of [`kind_numbers`].
pub(super) fn kinds_from([input, cache_write, cache_read, output]: [u64; 4]) -> Counts {
    Counts {
        input,
        cache_write,
        cache_read,
        output,
    }
}
