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

/// Appends `n` in decimal.
pub(super) fn num(out: &mut String, mut n: u64) {
    // u64::MAX has 20 digits.
    let mut digits = [b'0'; 20];
    let mut at = digits.len();
    loop {
        at -= 1;
        digits[at] += u8::try_from(n % 10).unwrap_or(0);
        n /= 10;
        if n == 0 {
            break;
        }
    }
    out.push_str(std::str::from_utf8(&digits[at..]).unwrap_or_default());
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
