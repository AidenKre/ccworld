//! ccworld's own JSON (ADR 0004): `Value`, which keeps key order, duplicate keys and numbers
//! as written, with its parser and writer.
//!
//! Every `Value` comes from the parser (nesting at most `MAX_DEPTH`) or from code, so the
//! recursive writer and `Drop` are safe; the hook and main threads keep the default stack size.
//!
//! Must not know: what any file means.

pub mod parse;
pub mod write;

pub use parse::{MAX_DEPTH, Next, ParseError, StreamError, parse, parse_pruned, parse_stream};

/// A JSON value as it was written.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number as its source text, so the reader picks the type and no precision is lost.
    Number(String),
    /// A string, unescaped.
    String(String),
    /// An array, in order.
    Array(Vec<Value>),
    /// An object's members in source order, duplicate keys kept.
    Object(Vec<(String, Value)>),
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::String(s.to_string())
    }
}

impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::String(s)
    }
}

impl From<u64> for Value {
    fn from(n: u64) -> Self {
        Value::Number(n.to_string())
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}

/// A number's text read as sign, whole part and what follows the point, by decimal arithmetic.
struct Decimal {
    /// The text began with `-`.
    negative: bool,
    /// Whole-number digits, without leading zeros (empty for zero).
    whole: String,
    /// Every digit after the point is zero.
    fraction_is_zero: bool,
    /// The first digit after the point is 5 or more.
    rounds_up: bool,
}

impl Decimal {
    /// Reads JSON number text; `None` if the exponent or the whole part is too large to be
    /// worth holding as digits.
    fn read(text: &str) -> Option<Decimal> {
        let (negative, rest) = match text.strip_prefix('-') {
            Some(r) => (true, r),
            None => (false, text),
        };
        let (mantissa, exp) = match rest.split_once(['e', 'E']) {
            Some((m, e)) => (m, e.strip_prefix('+').unwrap_or(e).parse::<i64>().ok()?),
            None => (rest, 0),
        };
        let (int_text, frac_text) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let digits = format!("{int_text}{frac_text}");
        let digits = digits.trim_start_matches('0');
        let scale = exp.checked_sub(i64::try_from(frac_text.len()).ok()?)?;
        let len = i64::try_from(digits.len()).ok()?;
        if scale >= 0 {
            if digits.is_empty() {
                return Some(Decimal::whole(negative, String::new()));
            }
            // 20 digits is the width of u64::MAX; a longer whole part fits no integer type.
            if len.checked_add(scale)? > 20 {
                return None;
            }
            let zeros = "0".repeat(usize::try_from(scale).ok()?);
            return Some(Decimal::whole(negative, format!("{digits}{zeros}")));
        }
        let cut = len.checked_add(scale)?;
        let (whole, fraction) = match usize::try_from(cut) {
            Ok(c) => digits.split_at(c),
            Err(_) => ("", digits),
        };
        // When cut < 0 the fraction has -cut leading zeros, so its first digit is 0.
        let first = if cut < 0 {
            b'0'
        } else {
            fraction.as_bytes().first().copied()?
        };
        Some(Decimal {
            negative,
            whole: whole.to_string(),
            fraction_is_zero: fraction.bytes().all(|b| b == b'0'),
            rounds_up: first >= b'5',
        })
    }

    /// A number with nothing after the point.
    fn whole(negative: bool, whole: String) -> Decimal {
        Decimal {
            negative,
            whole,
            fraction_is_zero: true,
            rounds_up: false,
        }
    }

    /// The whole part as a `u64`, `None` when it does not fit.
    fn whole_u64(&self) -> Option<u64> {
        if self.whole.is_empty() {
            Some(0)
        } else {
            self.whole.parse().ok()
        }
    }
}

impl Value {
    /// A number from its text, or `None` unless the text is a JSON number (`-0`, `1.50`, `1e3`
    /// are; `""`, `+1`, `1,2` are not). Use this instead of `Value::Number` for untrusted text.
    #[must_use]
    pub fn number(text: &str) -> Option<Value> {
        write::is_number(text).then(|| Value::Number(text.to_string()))
    }

    /// The last member named `key`, or `None` if this is not an object or has no such member.
    /// The last wins, as in JavaScript's `JSON.parse`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_object()?
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// True if any object, at any depth, has the same key twice.
    #[must_use]
    pub fn duplicate_keys(&self) -> bool {
        match self {
            Value::Array(items) => items.iter().any(Value::duplicate_keys),
            Value::Object(members) => {
                members
                    .iter()
                    .enumerate()
                    .any(|(i, (k, _))| members[..i].iter().any(|(earlier, _)| earlier == k))
                    || members.iter().any(|(_, v)| v.duplicate_keys())
            }
            _ => false,
        }
    }

    /// Follows `path` through nested objects with `get`; an empty path is `self`.
    #[must_use]
    pub fn get_path(&self, path: &[&str]) -> Option<&Value> {
        path.iter().try_fold(self, |v, key| v.get(key))
    }

    /// The text of a string value.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    /// The boolean of a `true` or `false` value.
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// A number with a whole, non-negative value that fits a `u64`: `3`, `3.0` and `3e0` all
    /// give 3, while `-1`, `1.5` and `1e400` give `None`.
    #[must_use]
    pub fn as_u64(&self) -> Option<u64> {
        let Value::Number(text) = self else {
            return None;
        };
        // Ids and pids are plain digits; the decimal reading below allocates for every number.
        if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
            return text.parse().ok();
        }
        let d = Decimal::read(text)?;
        let n = d.whole_u64()?;
        (d.fraction_is_zero && (!d.negative || n == 0)).then_some(n)
    }

    /// A number with a whole value that fits an `i64`, by the same rule as `as_u64`.
    #[must_use]
    pub fn as_i64(&self) -> Option<i64> {
        let Value::Number(text) = self else {
            return None;
        };
        let d = Decimal::read(text)?;
        if !d.fraction_is_zero {
            return None;
        }
        let sign = if d.negative { "-" } else { "" };
        let whole = if d.whole.is_empty() { "0" } else { &d.whole };
        format!("{sign}{whole}").parse().ok()
    }

    /// A number as a float; `None` if it overflows to infinity (`1e400`).
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        let Value::Number(text) = self else {
            return None;
        };
        text.parse::<f64>().ok().filter(|f| f.is_finite())
    }

    /// A non-negative number rounded half up to a `u64` by decimal arithmetic, with no float
    /// cast: `61.5` gives 62 and `6.15e1` gives 62. `None` for a negative number or one over
    /// `u64`.
    #[must_use]
    pub fn as_u64_rounded(&self) -> Option<u64> {
        let Value::Number(text) = self else {
            return None;
        };
        let d = Decimal::read(text)?;
        let whole = d.whole_u64()?;
        let n = if d.rounds_up {
            whole.checked_add(1)?
        } else {
            whole
        };
        (!d.negative || n == 0).then_some(n)
    }

    /// The elements of an array.
    #[must_use]
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    /// The members of an object, in source order.
    #[must_use]
    pub fn as_object(&self) -> Option<&[(String, Value)]> {
        match self {
            Value::Object(m) => Some(m),
            _ => None,
        }
    }

    /// Sets the last member named `key` in place, or appends one; `false` (and no change) if
    /// this is not an object.
    pub fn set(&mut self, key: &str, v: Value) -> bool {
        let Value::Object(members) = self else {
            return false;
        };
        match members.iter_mut().rev().find(|(k, _)| k == key) {
            Some((_, slot)) => *slot = v,
            None => members.push((key.to_string(), v)),
        }
        true
    }

    /// Removes every member named `key` and returns the value `get` would have found (the
    /// last one).
    pub fn remove(&mut self, key: &str) -> Option<Value> {
        let Value::Object(members) = self else {
            return None;
        };
        let at = members.iter().rposition(|(k, _)| k == key)?;
        let last = members.remove(at).1;
        members.retain(|(k, _)| k != key);
        Some(last)
    }

    /// The last member named `key`, for editing in place.
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        let Value::Object(members) = self else {
            return None;
        };
        members
            .iter_mut()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// Writes with no whitespace.
    #[must_use]
    pub fn to_compact(&self) -> String {
        let mut out = String::new();
        write::write_value(self, None, &mut out);
        out
    }

    /// Writes as `JSON.stringify(v, null, 2)` does: two-space indent, `"key": value`, and `[]`
    /// or `{}` for an empty container. No trailing newline.
    #[must_use]
    pub fn to_pretty(&self) -> String {
        let mut out = String::new();
        write::write_value(self, Some(0), &mut out);
        out
    }
}
