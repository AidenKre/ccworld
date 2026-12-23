//! The pieces of compact JSON the history file's writer puts together by hand: numbers, quoted
//! text and separated lists appended to one reused `String`, with no tree of values between.
//! Byte for byte what `ccworld_json::Value::to_compact` gives for the same data.
//!
//! Must not know: what any member of the file means, where the file is.

use ccworld_json::write::quote_into;

/// A number that may be a bucket's key: written between quotes, as `to_string` would.
pub(super) trait Key: Copy {
    /// Appends the key's decimal text.
    fn put(self, out: &mut String);
}

impl Key for u64 {
    fn put(self, out: &mut String) {
        num(out, self);
    }
}

impl Key for i64 {
    fn put(self, out: &mut String) {
        if self < 0 {
            out.push('-');
        }
        num(out, self.unsigned_abs());
    }
}

/// The decimal text of 0 to 99, two digits each, `00` first.
const PAIRS: [u8; 200] = {
    let mut table = [0; 200];
    let (mut tens, mut at) = (0_u8, 0_usize);
    while tens < 10 {
        let mut ones = 0_u8;
        while ones < 10 {
            table[at] = b'0' + tens;
            table[at + 1] = b'0' + ones;
            at += 2;
            ones += 1;
        }
        tens += 1;
    }
    table
};

/// Appends `n` in decimal.
pub(super) fn num(out: &mut String, mut n: u64) {
    // Most numbers in a history are a digit or two.
    if n < 10 {
        out.push(char::from(b'0' + u8::try_from(n).unwrap_or(0)));
        return;
    }
    // u64::MAX has 20 digits, found two at a time from the right.
    let mut digits = [b'0'; 20];
    let mut at = digits.len();
    while n >= 100 {
        let pair = usize::try_from(n % 100).unwrap_or(0) * 2;
        n /= 100;
        at -= 2;
        digits[at..at + 2].copy_from_slice(&PAIRS[pair..pair + 2]);
    }
    let pair = usize::try_from(n).unwrap_or(0) * 2;
    if n >= 10 {
        at -= 2;
        digits[at..at + 2].copy_from_slice(&PAIRS[pair..pair + 2]);
    } else {
        at -= 1;
        digits[at] = PAIRS[pair + 1];
    }
    // One character at a time: validating the digits as text cost about as much as finding them.
    out.extend(digits[at..].iter().map(|&d| char::from(d)));
}

/// Appends `"<n as 16 lowercase hex digits>"`.
pub(super) fn hex16(out: &mut String, n: u64) {
    out.push('"');
    for shift in (0..64).step_by(4).rev() {
        let digit = u32::try_from((n >> shift) & 0xf).unwrap_or(0);
        out.push(char::from_digit(digit, 16).unwrap_or('0'));
    }
    out.push('"');
}

/// Appends `"<key>":`.
pub(super) fn member(out: &mut String, key: impl Key) {
    out.push('"');
    key.put(out);
    out.push_str("\":");
}

/// Appends `"<name>":` with the name escaped.
pub(super) fn named(out: &mut String, name: &str) {
    quote_into(name, out);
    out.push(':');
}

/// Appends `[a,b,c]`.
pub(super) fn numbers(out: &mut String, items: &[u64]) {
    array(out, items, |out, n| num(out, *n));
}

/// Appends `open`, the items each written by `put` with a comma between, then `close`.
fn list<T>(
    out: &mut String,
    items: impl IntoIterator<Item = T>,
    (open, close): (char, char),
    mut put: impl FnMut(&mut String, T),
) {
    out.push(open);
    for (i, item) in items.into_iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        put(out, item);
    }
    out.push(close);
}

/// Appends `[`, the items each written by `put` with commas between, then `]`.
pub(super) fn array<T>(
    out: &mut String,
    items: impl IntoIterator<Item = T>,
    put: impl FnMut(&mut String, T),
) {
    list(out, items, ('[', ']'), put);
}

/// Appends `{`, the members each written whole (key, colon, value) by `put` with commas
/// between, then `}`.
pub(super) fn object<T>(
    out: &mut String,
    items: impl IntoIterator<Item = T>,
    put: impl FnMut(&mut String, T),
) {
    list(out, items, ('{', '}'), put);
}

#[cfg(test)]
mod tests;
