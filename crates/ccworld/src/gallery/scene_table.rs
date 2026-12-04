//! The reference table of coarse block colours, parsed strictly.
//!
//! Shared by the gallery entry and `tests/art_scene.rs`, which includes this file by path, so it
//! uses the standard library only. Must not know: the scene, the canvas, or colour types.

/// Block columns across the scene.
pub const BX: usize = 34;
/// Block rows down the scene.
pub const BY: usize = 20;

/// One block's mean colour: red, green, blue.
pub type Block = [u8; 3];

/// Parses the table text: a comment line, then exactly `BY` rows of `BX` lower-case `rrggbb`
/// tokens separated by single spaces. The error names the offending line.
pub fn parse(text: &str) -> Result<Vec<Vec<Block>>, String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() != BY + 1 || !lines.first().is_some_and(|l| l.starts_with('#')) {
        return Err(format!(
            "expected a comment line and {BY} rows, got {} lines",
            lines.len()
        ));
    }
    lines
        .iter()
        .enumerate()
        .skip(1)
        .map(|(n, line)| {
            let row: Vec<Block> = line
                .split(' ')
                .map(|t| token(t).ok_or_else(|| format!("line {}: bad token {t:?}", n + 1)))
                .collect::<Result<_, _>>()?;
            if row.len() == BX {
                Ok(row)
            } else {
                Err(format!("line {}: {} tokens, want {BX}", n + 1, row.len()))
            }
        })
        .collect()
}

/// One `rrggbb` token (lower-case hex only), or `None`.
fn token(t: &str) -> Option<Block> {
    let hex = t
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    let part = |i: usize| t.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
    if t.len() == 6 && hex {
        Some([part(0)?, part(2)?, part(4)?])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{BX, BY, parse};

    #[test]
    fn the_table_parses_strictly() {
        let row = vec!["0a1b2c"; BX].join(" ");
        let good = format!("# c\n{}\n", vec![row.as_str(); BY].join("\n"));
        let table = parse(&good).expect("good table");
        assert_eq!(table[19][33], [0x0a, 0x1b, 0x2c]);
        assert!(parse(&good.replacen("# c\n", "", 1)).is_err(), "no comment");
        for bad in ["0A1B2C", "0a1b2", "0a1b2c3", "0a1b2g"] {
            let err = parse(&good.replacen("0a1b2c", bad, 1)).unwrap_err();
            assert!(err.contains("line 2"), "{bad}: {err}");
        }
        let err = parse(&good.replacen(" 0a1b2c", "", 1)).unwrap_err();
        assert!(err.contains("line 2") && err.contains("33 tokens"), "{err}");
        assert!(parse(&format!("{good}{row}\n")).is_err(), "21 rows");
    }
}
