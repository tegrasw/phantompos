//! Decoded ZPL commands (the command log of a ZPL connection).

use serde::{Deserialize, Serialize};

use super::encoding::ZplEncoding;

/// One item of the command log: the same shape as the ESC/POS
/// [`DecodedCommand`](crate::DecodedCommand), so the UI renders both the
/// same way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZplDecoded {
    /// Offset of the first byte in the connection stream.
    pub offset: u64,
    /// The exact bytes of this item (line breaks before a command belong to
    /// it). Concatenating `bytes` of every item reproduces the stream.
    pub bytes: Vec<u8>,
    /// What the bytes mean.
    pub command: ZplCommand,
}

/// Field or barcode orientation (`N`, `R`, `I`, `B`). Only `normal` is
/// drawn; the others are logged and the field is left out of the label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Orientation {
    /// `N`
    Normal,
    /// `R`: 90 degrees clockwise.
    Rotated,
    /// `I`: 180 degrees.
    Inverted,
    /// `B`: 270 degrees (read from the bottom up).
    Bottom,
}

impl Orientation {
    pub(crate) fn from_byte(b: u8) -> Option<Self> {
        match b.to_ascii_uppercase() {
            b'N' => Some(Self::Normal),
            b'R' => Some(Self::Rotated),
            b'I' => Some(Self::Inverted),
            b'B' => Some(Self::Bottom),
            _ => None,
        }
    }
}

/// `^FO` / `^FT` justification (`z`, firmware x.14 and later).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Justification {
    /// `0`
    Left,
    /// `1`: the position is the right edge of the field.
    Right,
    /// `2`: script dependent; drawn as left.
    Auto,
}

/// `^GB` line colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineColor {
    /// `B`
    #[default]
    Black,
    /// `W`
    White,
}

/// `^BC` mode (`m`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Code128Mode {
    /// `N`: subsets chosen by start and invocation codes in the data.
    #[default]
    None,
    /// `U`: UCC case mode (not drawn).
    Ucc,
    /// `A`: automatic subset selection.
    Automatic,
    /// `D`: UCC/EAN mode (not drawn).
    UccEan,
}

/// Why a log item is `unknown`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ZplUnknownReason {
    /// A prefix and a command name that this version does not know.
    UnknownCommand,
    /// Bytes between commands that are not a command (ignored by the
    /// printer).
    StrayData,
    /// The stream ended inside a command name.
    Incomplete,
}

/// A decoded ZPL command. Numeric parameters are `null` when omitted or not
/// a number; the label builder then applies the default of the Zebra guide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ZplCommand {
    /// `^XA` - start of a label format.
    StartFormat,
    /// `^XZ` - end of a label format: the label is printed.
    EndFormat,
    /// `^FX` - comment.
    Comment { text: String },
    /// `^FO x,y,z` - field origin (top-left corner of the field).
    FieldOrigin {
        x: Option<u32>,
        y: Option<u32>,
        justification: Option<Justification>,
    },
    /// `^FT x,y,z` - field typeset (text baseline, barcode base, box bottom).
    FieldTypeset {
        x: Option<u32>,
        y: Option<u32>,
        justification: Option<Justification>,
    },
    /// `^FD` - field data, decoded with the active `^CI` encoding (and the
    /// `^FH` escapes of the field).
    FieldData { text: String },
    /// `^FS` - field separator.
    FieldSeparator,
    /// `^FH a` - hexadecimal escapes in the next field data.
    FieldHex { indicator: String },
    /// `^FW o` - default field orientation.
    FieldOrientation { orientation: Option<Orientation> },
    /// `^Afo,h,w` - font of the current field (`null` font: the `^CF` one).
    Font {
        font: Option<String>,
        orientation: Option<Orientation>,
        height: Option<u32>,
        width: Option<u32>,
    },
    /// `^CFf,h,w` - default font.
    DefaultFont {
        font: Option<String>,
        height: Option<u32>,
        width: Option<u32>,
    },
    /// `^CI a` - character encoding. `encoding` is `null` for a set this
    /// version does not implement (the previous one stays in effect).
    ChangeEncoding {
        value: Option<u32>,
        encoding: Option<ZplEncoding>,
    },
    /// `^PW a` - print width.
    PrintWidth { dots: Option<u32> },
    /// `^LL y` - label length.
    LabelLength { dots: Option<u32> },
    /// `^LH x,y` - label home.
    LabelHome { x: Option<u32>, y: Option<u32> },
    /// `^PQ q` - print quantity (copies). Pause, replicate and cut
    /// parameters are logged in `params` only.
    PrintQuantity { quantity: Option<u32> },
    /// `^GB w,h,t,c,r` - graphic box or line.
    GraphicBox {
        width: Option<u32>,
        height: Option<u32>,
        thickness: Option<u32>,
        color: Option<LineColor>,
        rounding: Option<u32>,
    },
    /// `^BY w,r,h` - barcode field defaults. `ratio` as sent (it has no
    /// effect on Code 128).
    BarcodeDefaults {
        module_width: Option<u32>,
        ratio: Option<String>,
        height: Option<u32>,
    },
    /// `^BC o,h,f,g,e,m` - Code 128 barcode for the current field.
    Code128 {
        orientation: Option<Orientation>,
        height: Option<u32>,
        interpretation_line: bool,
        interpretation_above: bool,
        ucc_check_digit: bool,
        mode: Code128Mode,
    },
    /// `~HS` - host status request.
    HostStatus,
    /// A known command with no effect on the drawing (media, darkness,
    /// speed, sensors...).
    Setting { command: String, params: String },
    /// A known command whose effect is not simulated (graphics, rotation,
    /// other symbologies...). Its field is left out of the label.
    Unsupported { command: String, params: String },
    /// Data of an oversized command (parameters over 64 KiB, such as a
    /// large `^GF` graphic), consumed in chunks of at most 64 KiB.
    SkippedData,
    /// Line breaks at the end of the stream (ignored by the printer).
    LineBreaks,
    /// Something that is not a known command.
    Unknown {
        reason: ZplUnknownReason,
        text: String,
    },
}
