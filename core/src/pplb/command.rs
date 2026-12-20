//! Decoded PPLB commands (the command log of a PPLB connection).

use serde::{Deserialize, Serialize};

use crate::CodePage;

/// One item of the command log: the same shape as the ESC/POS
/// [`DecodedCommand`](crate::DecodedCommand) and the ZPL
/// [`ZplDecoded`](crate::zpl::ZplDecoded), so the UI renders all three the
/// same way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PplbDecoded {
    /// Offset of the first byte in the connection stream.
    pub offset: u64,
    /// The exact bytes of this item: blank lines before the command, the
    /// command and its line break. Concatenating `bytes` of every item
    /// reproduces the stream.
    pub bytes: Vec<u8>,
    /// What the bytes mean.
    pub command: PplbCommand,
}

/// Line drawing mode (`LO`, `LW`, `LE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineMode {
    /// `LO`: black, overwriting what is below.
    Black,
    /// `LW`: white.
    White,
    /// `LE`: exclusive or with what is below (not drawn).
    Xor,
}

/// How labels are separated (`Q` second parameter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Media {
    /// Labels with a gap of `dots` between them (`0`: continuous media).
    Gap { dots: u32 },
    /// A black mark of `dots` on the back (`B` followed by the thickness).
    BlackMark { dots: u32 },
}

/// Why a log item is `unknown`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PplbUnknownReason {
    /// A line that does not start with a command this version knows.
    UnknownCommand,
    /// The stream ended before the line break: the printer does not run a
    /// command without its line feed.
    Incomplete,
    /// A line longer than [`MAX_LINE`](super::MAX_LINE), cut there.
    LineTooLong,
}

/// A decoded PPLB command. Numeric parameters are `null` when omitted or
/// not a number; the label builder then applies the default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PplbCommand {
    /// `N` - clears the image buffer.
    ClearBuffer,
    /// `P p1,p2` - prints the image buffer: `labels` labels, `copies`
    /// copies of each.
    Print {
        labels: Option<u32>,
        copies: Option<u32>,
    },
    /// `q p1` - label width in dots.
    LabelWidth { width: Option<u32> },
    /// `Q p1,p2,p3` - label length in dots, the gap or black mark, and the
    /// form offset.
    FormLength {
        length: Option<u32>,
        media: Option<Media>,
        offset: Option<i32>,
    },
    /// `R p1,p2` - reference point added to every position.
    ReferencePoint { x: Option<u32>, y: Option<u32> },
    /// `A` - text.
    Text {
        x: Option<u32>,
        y: Option<u32>,
        rotation: Option<u32>,
        /// As sent: `1` to `5` are the resident fonts, `A` to `Z` soft
        /// fonts.
        font: String,
        horizontal: Option<u32>,
        vertical: Option<u32>,
        /// `R`: white on black.
        reverse: bool,
        /// The quoted parts of the data, unescaped and decoded with the
        /// current code page; `null` when there are none.
        text: Option<String>,
        /// The data also names variables or counters (`V00`, `C0`), which
        /// are not simulated.
        variables: bool,
    },
    /// `B` - one-dimensional barcode.
    Barcode {
        x: Option<u32>,
        y: Option<u32>,
        rotation: Option<u32>,
        /// As sent: `1` is Code 128 (automatic subsets), `1A`, `1B` and
        /// `1C` force a subset; other values are other symbologies.
        symbology: String,
        narrow: Option<u32>,
        wide: Option<u32>,
        height: Option<u32>,
        /// `B`: print the human readable line.
        readable: bool,
        text: Option<String>,
        variables: bool,
    },
    /// `I p1,p2,p3` - character set. `encoding` is the code page now used
    /// to decode text, `null` when the page is not simulated (the previous
    /// one stays).
    CodePage {
        bits: Option<u32>,
        page: String,
        country: Option<String>,
        encoding: Option<CodePage>,
    },
    /// `X p1,p2,p3,p4,p5` - box from (`x`, `y`) to (`xEnd`, `yEnd`).
    Box {
        x: Option<u32>,
        y: Option<u32>,
        thickness: Option<u32>,
        x_end: Option<u32>,
        y_end: Option<u32>,
    },
    /// `LO`, `LW`, `LE` - filled rectangle (a line).
    Line {
        mode: LineMode,
        x: Option<u32>,
        y: Option<u32>,
        width: Option<u32>,
        height: Option<u32>,
    },
    /// A media or printer setting with no effect on the drawing (`D`
    /// density, `S` speed, `O` options, `Z` direction, `JF` / `JB`
    /// backfeed, `Y` serial port).
    Setting { name: String, value: String },
    /// `;` - comment line.
    Comment { text: String },
    /// A known command that is not simulated (2D barcodes, graphics,
    /// forms, variables, counters, soft fonts, status...). `name` is its
    /// mnemonic.
    Unsupported { name: String },
    /// Line breaks after the last command.
    BlankLines,
    /// Not a command.
    Unknown { reason: PplbUnknownReason },
}
