//! The OSC 66 text-size probe.
//!
//! Must not know: sessions.

/// Asks where the cursor is three times: after a carriage return, after a space drawn two
/// cells wide (`w=2`), and after a space drawn at scale 2 (`s=2`). The three answers arrive
/// as cursor position reports; their columns go to `scale_supported`.
pub const PROBE: &[u8] = b"\r\x1b[6n\x1b]66;w=2; \x07\x1b[6n\x1b]66;s=2; \x07\x1b[6n";

/// Whether the terminal draws scaled text, from the columns of the three reports `PROBE`
/// asks for, in order: the scaled space must have moved the cursor exactly two cells.
pub fn scale_supported(cols: &[u16]) -> bool {
    match cols {
        [_, width, scale] => width.checked_add(2) == Some(*scale),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{PROBE, scale_supported};

    #[test]
    fn probe_bytes_are_pinned() {
        let want = b"\r\x1b[6n\x1b]66;w=2; \x07\x1b[6n\x1b]66;s=2; \x07\x1b[6n";
        assert_eq!(PROBE, want);
    }

    #[test]
    fn a_scaled_space_two_cells_wide_means_scale_is_supported() {
        assert!(scale_supported(&[1, 3, 5]));
    }

    #[test]
    fn a_cursor_that_did_not_move_two_cells_means_no_scale() {
        assert!(!scale_supported(&[1, 1, 1]));
        assert!(!scale_supported(&[1, 3, 3]));
        assert!(!scale_supported(&[1, 3, 4]));
        assert!(!scale_supported(&[1, 3, 6]));
        assert!(!scale_supported(&[1, u16::MAX, 1]));
    }

    #[test]
    fn the_wrong_number_of_reports_means_no_scale() {
        assert!(!scale_supported(&[]));
        assert!(!scale_supported(&[3, 5]));
        assert!(!scale_supported(&[1, 3, 5, 7]));
    }
}
