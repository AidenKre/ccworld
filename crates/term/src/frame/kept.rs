//! Keeping the list of cells that do not fit in a word as short as the cells that use it.
//!
//! Must not know: how a frame is drawn or written to the terminal.

use super::{Frame, pack};

/// How many entries beyond twice the number of cells that point into the list it may hold
/// before it is rebuilt. A rebuild reads every word, so this keeps one from following a few
/// rewrites of a frame with only a few such cells.
const SLACK: usize = 64;

impl Frame {
    /// Rebuilds the list of cells kept elsewhere when it has grown past twice the cells that
    /// use it, since a write leaves its cell's old entry behind. Cells that shared an entry
    /// still share one, so a frame filled with such a cell does not grow a list of its size.
    pub(super) fn compact_if_long(&mut self) {
        if self.elsewhere.len() <= 2 * self.kept + SLACK {
            return;
        }
        let mut moved = vec![usize::MAX; self.elsewhere.len()];
        let mut live = Vec::new();
        for word in &mut self.words {
            if !pack::is_elsewhere(*word) {
                continue;
            }
            let old = pack::index_of(*word);
            let (Some(&cell), Some(slot)) = (self.elsewhere.get(old), moved.get_mut(old)) else {
                continue;
            };
            if *slot == usize::MAX {
                *slot = live.len();
                live.push(cell);
            }
            *word = pack::elsewhere(*slot);
        }
        self.elsewhere = live;
    }
}

#[cfg(test)]
mod tests {
    use super::SLACK;
    use crate::frame::{Cell, Frame, Rgb, Style};

    fn kept(ch: char, shade: u8) -> Cell {
        let style = Style {
            fg: Rgb::new(shade, 0, 0),
            bg: Rgb::new(0, shade, 0),
            bold: shade.is_multiple_of(2),
        };
        Cell::Glyph { ch, style }
    }

    #[test]
    fn a_cell_rewritten_again_and_again_beside_another_keeps_the_list_short() {
        let mut f = Frame::new(5, 3, Cell::Covered);
        let still = kept('雪', 1);
        f.set(4, 2, still);
        let mut longest = 0;
        for round in 0..6000u32 {
            let shade = u8::try_from(round % 200).unwrap_or(0);
            let now = kept(if round % 2 == 0 { '默' } else { '😀' }, shade);
            f.set(1, 1, now);
            longest = longest.max(f.elsewhere.len());
            assert_eq!(f.get(1, 1), Some(now), "round {round}");
            assert_eq!(f.get(4, 2), Some(still), "round {round}");
        }
        // Two cells use the list; the bound is twice that, plus the slack, plus the entry
        // written just before the rebuild.
        assert!(longest <= 2 * 2 + SLACK + 1, "the list reached {longest}");
        let mut copy = Frame::new(1, 1, Cell::Covered);
        copy.clone_from(&f);
        assert_eq!(copy, f);
        assert_eq!(copy.get(4, 2), Some(still));
        assert_eq!(copy.cells().count(), 15);
    }

    #[test]
    fn cells_that_shared_an_entry_still_share_one_after_a_rebuild() {
        let fill = kept('雪', 7);
        let mut f = Frame::new(30, 20, fill);
        let mut rebuilt = false;
        for round in 0..3000u32 {
            let shade = u8::try_from(round % 200).unwrap_or(0);
            let before = f.elsewhere.len();
            f.set(3, 3, kept('默', shade));
            let after = f.elsewhere.len();
            assert!(after <= 2 * f.kept + SLACK + 1, "round {round}: {after}");
            if after < before {
                // The 599 cells of the fill share one entry and the written cell has one; a
                // rebuild that gave every cell its own would leave 600.
                assert_eq!(after, 2, "round {round}");
                rebuilt = true;
            }
        }
        assert!(rebuilt, "the list was never rebuilt");
        assert_eq!(f.kept, 600);
        assert_eq!(f.cells().filter(|c| *c == fill).count(), 599);
    }

    #[test]
    fn a_short_list_is_left_as_it_is() {
        let mut f = Frame::new(3, 1, Cell::Covered);
        f.set(0, 0, kept('雪', 1));
        f.set(0, 0, kept('默', 2));
        let before = f.elsewhere.clone();
        f.compact_if_long();
        assert_eq!(f.elsewhere, before);
        assert_eq!(f.get(0, 0), Some(kept('默', 2)));
    }
}
