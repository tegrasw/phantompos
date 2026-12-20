//! Resident bitmap fonts A to H: cell sizes, gaps and baselines.
//!
//! Source: Zebra ZPL programming guide, "Font Matrices" (8 and 12 dot/mm
//! tables) and "Proportional and Fixed Spacing" (intercharacter gap and
//! baseline). In dots, the cell (height x width) is the same at 203 and
//! 300 dpi except for E (28 x 15 / 42 x 20) and H (21 x 13 / 34 x 22). The
//! characters-per-inch column of the 203 dpi table confirms that the advance
//! is the width plus the gap (A: 203 / 33.3 = 6 = 5 + 1).
//!
//! Deliberate approximation: the guide gives gaps and baselines only for
//! the 203 dpi matrices. For E and H at 300 dpi they are scaled from the
//! 203 dpi values (gap by the width ratio, baseline by the height ratio)
//! and flagged as approximate; a real printer check is pending (SPEC).

use serde::{Deserialize, Serialize};

/// Print resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(into = "u16", try_from = "u16")]
pub enum Dpi {
    /// 203 dpi, 8 dots per mm. Default.
    #[default]
    Dpi203,
    /// 300 dpi, 12 dots per mm.
    Dpi300,
}

impl Dpi {
    /// Dots per inch.
    pub fn value(self) -> u16 {
        match self {
            Self::Dpi203 => 203,
            Self::Dpi300 => 300,
        }
    }

    /// Dots per millimetre, as Zebra names the printheads.
    pub fn dots_per_mm(self) -> u32 {
        match self {
            Self::Dpi203 => 8,
            Self::Dpi300 => 12,
        }
    }

    /// Widest printable label: 104 mm (4.09 in printheads).
    pub fn max_width(self) -> u32 {
        match self {
            Self::Dpi203 => 832,
            Self::Dpi300 => 1228,
        }
    }

    /// Dots in `mm` millimetres. Zebra printheads are 8 and 12 dots/mm
    /// (203.2 and 304.8 dpi), so 104 mm is the 832 dots of a 4 in head.
    pub fn dots(self, mm: u32) -> u32 {
        mm.saturating_mul(self.dots_per_mm())
    }
}

impl From<Dpi> for u16 {
    fn from(dpi: Dpi) -> u16 {
        dpi.value()
    }
}

impl TryFrom<u16> for Dpi {
    type Error = String;

    fn try_from(value: u16) -> Result<Self, Self::Error> {
        match value {
            203 => Ok(Self::Dpi203),
            300 => Ok(Self::Dpi300),
            other => Err(format!(
                "unsupported resolution {other} (expected 203 or 300)"
            )),
        }
    }
}

/// Cell of one bitmap font at magnification 1, in dots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FontMatrix {
    pub height: u32,
    pub width: u32,
    pub gap: u32,
    pub baseline: u32,
    /// Gap and baseline scaled, not from the guide (E and H at 300 dpi).
    pub approximate: bool,
}

const fn matrix(height: u32, width: u32, gap: u32, baseline: u32) -> FontMatrix {
    FontMatrix {
        height,
        width,
        gap,
        baseline,
        approximate: false,
    }
}

/// The matrix of resident bitmap font `font` (`A` to `H`), or `None` for a
/// scalable, downloaded or unknown font.
pub(crate) fn bitmap_font(font: u8, dpi: Dpi) -> Option<FontMatrix> {
    let m = match (font.to_ascii_uppercase(), dpi) {
        (b'A', _) => matrix(9, 5, 1, 7),
        (b'B', _) => matrix(11, 7, 2, 11),
        (b'C' | b'D', _) => matrix(18, 10, 2, 14),
        (b'E', Dpi::Dpi203) => matrix(28, 15, 5, 23),
        // 5 x 20 / 15 = 6.7 and 23 x 42 / 28 = 34.5, rounded.
        (b'E', Dpi::Dpi300) => FontMatrix {
            approximate: true,
            ..matrix(42, 20, 7, 35)
        },
        (b'F', _) => matrix(26, 13, 3, 21),
        (b'G', _) => matrix(60, 40, 8, 48),
        (b'H', Dpi::Dpi203) => matrix(21, 13, 6, 21),
        // 6 x 22 / 13 = 10.2 and 21 x 34 / 21 = 34.
        (b'H', Dpi::Dpi300) => FontMatrix {
            approximate: true,
            ..matrix(34, 22, 10, 34)
        },
        _ => return None,
    };
    Some(m)
}

/// Magnification of a bitmap font for a requested size (`^A` / `^CF`).
///
/// The guide accepts "multiples of height from 1 to 10 times the standard
/// height" (likewise for width), and a size given for one axis only scales
/// the other proportionally. Deliberate choice: a size that is not a
/// multiple uses the next lower multiple (at least 1); the guide does not
/// say how it is rounded.
pub(crate) fn magnification(
    matrix: FontMatrix,
    height: Option<u32>,
    width: Option<u32>,
) -> (u32, u32) {
    let scale = |size: u32, base: u32| size.checked_div(base).unwrap_or(1).clamp(1, 10);
    let h = height.filter(|&h| h > 0).map(|h| scale(h, matrix.height));
    let w = width.filter(|&w| w > 0).map(|w| scale(w, matrix.width));
    match (h, w) {
        (Some(h), Some(w)) => (h, w),
        (Some(h), None) => (h, h),
        (None, Some(w)) => (w, w),
        (None, None) => (1, 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advance_matches_characters_per_inch() {
        // 8 dot/mm table, characters per inch column.
        let cpi = [
            (b'A', 33.3),
            (b'B', 22.7),
            (b'D', 16.9),
            (b'E', 10.2),
            (b'F', 12.7),
            (b'G', 4.2),
            (b'H', 10.8),
        ];
        for (font, cpi) in cpi {
            let m = bitmap_font(font, Dpi::Dpi203).unwrap();
            let advance = f64::from(m.width + m.gap);
            assert!((203.0 / cpi - advance).abs() < 0.6, "font {}", font as char);
        }
    }

    #[test]
    fn magnification_rules() {
        let d = bitmap_font(b'D', Dpi::Dpi203).unwrap();
        assert_eq!(magnification(d, Some(36), Some(20)), (2, 2));
        assert_eq!(magnification(d, Some(54), None), (3, 3));
        assert_eq!(magnification(d, None, Some(30)), (3, 3));
        assert_eq!(magnification(d, Some(30), Some(15)), (1, 1));
        assert_eq!(magnification(d, Some(9), Some(5)), (1, 1));
        assert_eq!(magnification(d, Some(500), Some(500)), (10, 10));
        assert_eq!(magnification(d, Some(0), Some(0)), (1, 1));
    }

    #[test]
    fn dpi_json_and_dots() {
        assert_eq!(serde_json::to_string(&Dpi::Dpi300).unwrap(), "300");
        assert_eq!(serde_json::from_str::<Dpi>("203").unwrap(), Dpi::Dpi203);
        assert!(serde_json::from_str::<Dpi>("600").is_err());
        assert_eq!(Dpi::Dpi203.dots(100), 800);
        assert_eq!(Dpi::Dpi300.dots(100), 1200);
        assert_eq!(Dpi::Dpi203.dots(104), Dpi::Dpi203.max_width());
    }
}
