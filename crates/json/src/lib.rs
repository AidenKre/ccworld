//! ccworld's own JSON (ADR 0004): `Value`, which keeps key order, duplicate keys and numbers
//! as written, with its parser and writer.
//!
//! Every `Value` comes from `parse` (nesting at most `MAX_DEPTH`) or from code, so the
//! recursive writer and `Drop` are safe; the hook and main threads keep the default stack size.
//!
//! Must not know: what any file means.

pub mod parse;
pub mod write;

pub use parse::{MAX_DEPTH, ParseError, parse};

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
