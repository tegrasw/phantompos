//! Resident fonts 1 to 5.
//!
//! The Argox and Elgin PPLB manuals name five internal fonts ("Fonte 5 não
//! possui caracteres minúsculos") but give no sizes. Argox describes PPLB
//! as compatible with Eltron's language, so the cells come from Zebra's EPL
//! Programming Guide (14245L-003), `A` command, font table:
//!
//! | Font | 203 dpi | 300 dpi |
//! | --- | --- | --- |
//! | 1 | 20.3 cpi, 8 x 12 dots | 25 cpi, 12 x 20 dots |
//! | 2 | 16.9 cpi, 10 x 16 dots | 18.75 cpi, 16 x 28 dots |
//! | 3 | 14.5 cpi, 12 x 20 dots | 15 cpi, 20 x 36 dots |
//! | 4 | 12.7 cpi, 14 x 24 dots | 12.5 cpi, 24 x 44 dots |
//! | 5 | 5.6 cpi, 32 x 48 dots | 6.25 cpi, 48 x 80 dots |
//!
//! "Fonts 1-5 are fixed pitch." The advance is the pitch in dots (dpi /
//! cpi: 203 / 20.3 = 10 for font 1), so at 203 dpi the listed width leaves
//! a gap of 2 dots (4 for font 5) and at 300 dpi none.
//!
//! Deliberate approximation: the guide gives no baseline; 5/6 of the cell
//! height (rounded down) is used. It only sizes the drawn glyphs, never a position.

use crate::zpl::Dpi;

/// One font cell at multiplier 1, in dots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Cell {
    pub width: u32,
    pub height: u32,
    pub advance: u32,
    pub baseline: u32,
}

const fn cell(width: u32, height: u32, advance: u32, baseline: u32) -> Cell {
    Cell {
        width,
        height,
        advance,
        baseline,
    }
}

/// The cell of resident font `font` (`1` to `5`).
pub(crate) fn resident(font: &str, dpi: Dpi) -> Option<Cell> {
    let cell = match (font, dpi) {
        ("1", Dpi::Dpi203) => cell(8, 12, 10, 10),
        ("2", Dpi::Dpi203) => cell(10, 16, 12, 13),
        ("3", Dpi::Dpi203) => cell(12, 20, 14, 16),
        ("4", Dpi::Dpi203) => cell(14, 24, 16, 20),
        ("5", Dpi::Dpi203) => cell(32, 48, 36, 40),
        ("1", Dpi::Dpi300) => cell(12, 20, 12, 16),
        ("2", Dpi::Dpi300) => cell(16, 28, 16, 23),
        ("3", Dpi::Dpi300) => cell(20, 36, 20, 30),
        ("4", Dpi::Dpi300) => cell(24, 44, 24, 36),
        ("5", Dpi::Dpi300) => cell(48, 80, 48, 66),
        _ => return None,
    };
    Some(cell)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitch_matches_the_guide() {
        // 203 dpi: 20.3, 16.9, 14.5, 12.7 and 5.6 characters per inch.
        let advances: Vec<u32> = ["1", "2", "3", "4", "5"]
            .iter()
            .map(|f| resident(f, Dpi::Dpi203).unwrap().advance)
            .collect();
        assert_eq!(advances, vec![10, 12, 14, 16, 36]);
        assert_eq!(resident("1", Dpi::Dpi203).unwrap().baseline, 10);
        assert_eq!(resident("5", Dpi::Dpi300).unwrap().baseline, 66);
        assert_eq!(resident("6", Dpi::Dpi203), None);
    }
}
