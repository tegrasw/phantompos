//! PPLB label builder: commands in, labels out.
//!
//! The label model is the ZPL one ([`Label`]), so both languages are drawn
//! and exported the same way.
//!
//! Rules (Elgin BPLB manual; Zebra's EPL guide where it is silent):
//!
//! * `N` clears the image buffer. `P p1,p2` prints it as `p1` labels of
//!   `p2` copies each (shown as one label with `copies = p1 x p2`). The
//!   buffer is kept after `P`: only `N` starts a new image, as on an
//!   Eltron printer.
//! * `q` (width), `Q` (length and gap) and `R` (reference point) are kept
//!   for the connection. `q` is capped at the 104 mm printhead. The gap of
//!   `Q` is drawn between labels; with a black mark the profile's gap is
//!   used. The `Q` offset is not simulated.
//! * Positions are dots from the top-left corner of the label, plus `R`.
//! * `A`: rotation 0 only (others are left out, noted); fonts 1 to 5
//!   (others, soft fonts, are left out, noted). Multipliers 1 to 24 (Argox:
//!   "1x1 to 24x24"); other values are clamped and noted. Font 5 has no
//!   lowercase letters; text with lowercase in font 5 is flagged
//!   approximate.
//! * `B`: Code 128 only (`1`, `1A`, `1B`, `1C`). The narrow bar is the
//!   module (1 to 10 dots, EPL table); the wide bar does not apply. The
//!   human readable line is centred under the bars, 2 dots below (3 at 300
//!   dpi), in font 2. No manual names its font, so it is flagged
//!   approximate. UCC/EAN types (`0`, `1E`) are noted as barcode options;
//!   other symbologies as unsupported.
//! * `X`: a box from (`p1`, `p2`) to (`p4`, `p5`) with lines `p3` thick,
//!   drawn inside it. `LO` and `LW` are filled rectangles, black and white.
//!   `LE` (exclusive or) is left out, noted.
//! * `I` selects the code page of the text (decoded by the parser): 437,
//!   850, 860 and 1252 are simulated. Another one is noted on every label
//!   printed while it is selected, and text keeps the previous code page.
//! * Text or barcodes that use variables or counters (`V`, `C`) are left
//!   out, noted. Between `FS` and `FE` a printer stores a form instead of
//!   drawing: those commands are ignored here, and `FR` (recall a form) is
//!   noted. `b` (2D barcodes), `GW`, `GG` (graphics) and `LS` (diagonal
//!   line) are noted as unsupported.

use super::command::{LineMode, PplbCommand, PplbDecoded};
use super::fonts::{Cell, resident};
use crate::barcode::code128_symbol;
use crate::bitmap::Bitmap;
use crate::zpl::code128::{PlainSubset, encode_plain};
use crate::zpl::label::clamp_i32;
use crate::zpl::{
    Label, LabelConfig, LabelElement, LabelNote, LineColor, MAX_BARCODE_HEIGHT, MAX_LABEL_LENGTH,
    NoteKind,
};

/// Largest text multiplier.
const MAX_MULTIPLIER: u32 = 24;

/// Builds labels from PPLB commands, one per connection.
#[derive(Debug, Clone)]
pub struct LabelBuilder {
    config: LabelConfig,
    width: Option<u32>,
    length: Option<u32>,
    gap: Option<u32>,
    reference: (u32, u32),
    elements: Vec<LabelElement>,
    notes: Vec<LabelNote>,
    storing_form: bool,
    /// An `I` code page the simulator cannot decode (text then keeps the
    /// previous one); noted on every label printed while it is selected.
    other_code_page: Option<String>,
}

impl LabelBuilder {
    pub fn new(config: LabelConfig) -> Self {
        Self {
            config,
            width: None,
            length: None,
            gap: None,
            reference: (0, 0),
            elements: Vec::new(),
            notes: Vec::new(),
            storing_form: false,
            other_code_page: None,
        }
    }

    pub fn config(&self) -> LabelConfig {
        self.config
    }

    /// Profile for labels printed from now on (`q` and `Q` still win).
    pub fn set_config(&mut self, config: LabelConfig) {
        self.config = config;
    }

    /// Elements in the image buffer.
    pub fn element_count(&self) -> usize {
        self.elements.len()
    }

    /// Applies a batch; returns the labels it printed.
    pub fn apply_all(&mut self, batch: &[PplbDecoded]) -> Vec<Label> {
        batch
            .iter()
            .filter_map(|decoded| self.apply(&decoded.command))
            .collect()
    }

    /// Applies one command; returns the label it printed, if any.
    pub fn apply(&mut self, command: &PplbCommand) -> Option<Label> {
        if self.storing_form {
            if matches!(command, PplbCommand::Unsupported { name } if name == "FE") {
                self.storing_form = false;
            }
            return None;
        }
        match command {
            PplbCommand::ClearBuffer => {
                self.elements.clear();
                self.notes.clear();
            }
            PplbCommand::Print { labels, copies } => {
                let labels = labels.unwrap_or(1).max(1);
                let copies = copies.unwrap_or(1).max(1);
                return Some(self.label(labels.saturating_mul(copies)));
            }
            PplbCommand::LabelWidth { width } => {
                if let Some(width) = width {
                    self.width = Some((*width).clamp(2, self.config.dpi.max_width()));
                }
            }
            PplbCommand::FormLength {
                length,
                gap,
                black_mark,
                ..
            } => {
                if let Some(length) = length {
                    self.length = Some((*length).clamp(1, MAX_LABEL_LENGTH));
                }
                if gap.is_some() {
                    self.gap = *gap;
                } else if black_mark.is_some() {
                    self.gap = None;
                }
            }
            PplbCommand::ReferencePoint { x, y } => {
                self.reference = (x.unwrap_or(0), y.unwrap_or(0));
            }
            PplbCommand::TextField {
                x,
                y,
                rotation,
                font,
                horizontal,
                vertical,
                reverse,
                text,
                variables,
            } => {
                let text = self.literal("A", text.as_deref(), *variables)?;
                if rotation.unwrap_or(0) != 0 {
                    self.note(NoteKind::Rotated, text);
                    return None;
                }
                let Some(cell) = resident(font, self.config.dpi) else {
                    self.note(NoteKind::Unsupported, format!("A font {font}"));
                    return None;
                };
                let h = self.multiplier(*horizontal);
                let v = self.multiplier(*vertical);
                let approximate = font == "5" && text.chars().any(char::is_lowercase);
                if approximate {
                    self.note(NoteKind::ApproximateFont, "5".to_owned());
                }
                let (x, y) = self.position(*x, *y);
                self.push_text(x, y, font, cell, (h, v), text, *reverse, approximate);
            }
            PplbCommand::Barcode {
                x,
                y,
                rotation,
                symbology,
                narrow,
                height,
                readable,
                text,
                variables,
                ..
            } => {
                let text = self.literal("B", text.as_deref(), *variables)?;
                if rotation.unwrap_or(0) != 0 {
                    self.note(NoteKind::Rotated, text);
                    return None;
                }
                let subset = match symbology.as_str() {
                    "1" => None,
                    "1A" => Some(PlainSubset::A),
                    "1B" => Some(PlainSubset::B),
                    "1C" => Some(PlainSubset::C),
                    "0" | "1E" | "1D" => {
                        self.note(NoteKind::BarcodeOption, format!("B {symbology} {text}"));
                        return None;
                    }
                    other => {
                        self.note(NoteKind::Unsupported, format!("B {other} {text}"));
                        return None;
                    }
                };
                let (x, y) = self.position(*x, *y);
                self.add_code128(x, y, subset, *narrow, *height, *readable, text);
            }
            PplbCommand::Box {
                x,
                y,
                thickness,
                x_end,
                y_end,
            } => {
                let (x0, y0) = (x.unwrap_or(0), y.unwrap_or(0));
                let (x1, y1) = (x_end.unwrap_or(x0), y_end.unwrap_or(y0));
                let thickness = thickness.unwrap_or(1).max(1);
                let width = x0.abs_diff(x1).max(thickness);
                let height = y0.abs_diff(y1).max(thickness);
                let (x, y) = self.position(Some(x0.min(x1)), Some(y0.min(y1)));
                self.push_box(x, y, width, height, thickness, LineColor::Black);
            }
            PplbCommand::Line {
                mode,
                x,
                y,
                width,
                height,
            } => {
                let color = match mode {
                    LineMode::Black => LineColor::Black,
                    LineMode::White => LineColor::White,
                    LineMode::Xor => {
                        self.note(NoteKind::Unsupported, "LE".to_owned());
                        return None;
                    }
                };
                let (width, height) = (width.unwrap_or(0), height.unwrap_or(0));
                if width == 0 || height == 0 {
                    return None;
                }
                let (x, y) = self.position(*x, *y);
                self.push_box(x, y, width, height, width.min(height), color);
            }
            PplbCommand::Unsupported { name } => match name.as_str() {
                "FS" => self.storing_form = true,
                "FR" | "b" | "GW" | "GG" | "LS" => self.note(NoteKind::Unsupported, name.clone()),
                _ => {}
            },
            PplbCommand::CodePage {
                bits,
                page,
                encoding,
                ..
            } => {
                self.other_code_page = match encoding {
                    Some(_) => None,
                    None => Some(format!(
                        "I{},{page}",
                        bits.map_or(String::new(), |b| b.to_string())
                    )),
                };
            }
            PplbCommand::Setting { .. }
            | PplbCommand::Comment { .. }
            | PplbCommand::BlankLines
            | PplbCommand::Unknown { .. } => {}
        }
        None
    }

    fn note(&mut self, kind: NoteKind, detail: String) {
        let note = LabelNote { kind, detail };
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }

    /// The text of a field, or `None` (noted) when it uses variables.
    fn literal(&mut self, command: &str, text: Option<&str>, variables: bool) -> Option<String> {
        if variables {
            let shown = text.unwrap_or_default();
            self.note(
                NoteKind::Unsupported,
                format!("{command} \"{shown}\" + V/C"),
            );
            return None;
        }
        text.filter(|t| !t.is_empty()).map(str::to_owned)
    }

    fn multiplier(&mut self, value: Option<u32>) -> u32 {
        let value = value.unwrap_or(1);
        if (1..=MAX_MULTIPLIER).contains(&value) {
            return value;
        }
        self.note(NoteKind::Unsupported, format!("A multiplier {value}"));
        value.clamp(1, MAX_MULTIPLIER)
    }

    fn position(&self, x: Option<u32>, y: Option<u32>) -> (i64, i64) {
        (
            i64::from(x.unwrap_or(0)).saturating_add(i64::from(self.reference.0)),
            i64::from(y.unwrap_or(0)).saturating_add(i64::from(self.reference.1)),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn push_text(
        &mut self,
        x: i64,
        y: i64,
        font: &str,
        cell: Cell,
        (h, v): (u32, u32),
        text: String,
        reverse: bool,
        approximate: bool,
    ) {
        let char_width = cell.width.saturating_mul(h);
        let advance = cell.advance.saturating_mul(h);
        let count = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
        let width = advance
            .saturating_mul(count.saturating_sub(1))
            .saturating_add(char_width);
        let char_height = cell.height.saturating_mul(v);
        self.elements.push(LabelElement::Text {
            x: clamp_i32(x),
            y: clamp_i32(y),
            font: font.to_owned(),
            char_width,
            char_height,
            advance,
            baseline: cell.baseline.saturating_mul(v),
            width,
            height: char_height,
            text,
            approximate,
            reverse,
        });
    }

    fn push_box(
        &mut self,
        x: i64,
        y: i64,
        width: u32,
        height: u32,
        thickness: u32,
        color: LineColor,
    ) {
        let width = width.min(32_000);
        let height = height.min(32_000);
        self.elements.push(LabelElement::Box {
            x: clamp_i32(x),
            y: clamp_i32(y),
            width,
            height,
            thickness: thickness.clamp(1, width.min(height).max(1)),
            color,
            rounding: 0,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn add_code128(
        &mut self,
        x: i64,
        y: i64,
        subset: Option<PlainSubset>,
        narrow: Option<u32>,
        height: Option<u32>,
        readable: bool,
        text: String,
    ) {
        let bytes: Option<Vec<u8>> = text
            .chars()
            .map(|c| u8::try_from(c).ok().filter(u8::is_ascii))
            .collect();
        let Some(encoded) = bytes.and_then(|b| encode_plain(&b, subset)) else {
            self.note(NoteKind::InvalidBarcode, text);
            return;
        };
        let symbol = code128_symbol(encoded.values, encoded.text);
        let module = narrow.unwrap_or(2).clamp(1, 10);
        let row = symbol.row(module);
        let width = u32::try_from(row.len()).unwrap_or(u32::MAX);
        let height = height.unwrap_or(50).clamp(1, MAX_BARCODE_HEIGHT);
        let mut bitmap = Bitmap::new(width, height);
        for (col, black) in (0_u32..).zip(&row) {
            if *black {
                bitmap.set(col, 0);
            }
        }
        for r in 1..height {
            bitmap.copy_row(0, r);
        }
        self.elements.push(LabelElement::Barcode {
            x: clamp_i32(x),
            y: clamp_i32(y),
            width,
            height,
            symbology: "code128".to_owned(),
            value: text,
            data: bitmap.to_base64(),
        });
        if !readable || symbol.hri.is_empty() {
            return;
        }
        let Some(cell) = resident("2", self.config.dpi) else {
            return;
        };
        let count = u32::try_from(symbol.hri.chars().count()).unwrap_or(u32::MAX);
        let text_width = cell
            .advance
            .saturating_mul(count.saturating_sub(1))
            .saturating_add(cell.width);
        let text_x = x.saturating_add((i64::from(width).saturating_sub(i64::from(text_width))) / 2);
        let gap = i64::from(self.config.dpi.dots_per_mm() / 4);
        let text_y = y.saturating_add(i64::from(height)).saturating_add(gap);
        self.push_text(text_x, text_y, "2", cell, (1, 1), symbol.hri, false, true);
    }

    fn label(&self, copies: u32) -> Label {
        let width = self.width.unwrap_or(self.config.width);
        let height = self.length.unwrap_or(self.config.height);
        let mut notes = self.notes.clone();
        if let Some(page) = &self.other_code_page {
            notes.push(LabelNote {
                kind: NoteKind::Unsupported,
                detail: page.clone(),
            });
        }
        for element in &self.elements {
            let (x, y, w, h, detail) = match element {
                LabelElement::Text {
                    x,
                    y,
                    width,
                    height,
                    text,
                    ..
                } => (*x, *y, *width, *height, text.clone()),
                LabelElement::Box {
                    x,
                    y,
                    width,
                    height,
                    ..
                } => (
                    *x,
                    *y,
                    *width,
                    *height,
                    format!("X {x},{y} {width}x{height}"),
                ),
                LabelElement::Barcode {
                    x,
                    y,
                    width,
                    height,
                    value,
                    ..
                } => (*x, *y, *width, *height, value.clone()),
            };
            let right = i64::from(x).saturating_add(i64::from(w));
            let bottom = i64::from(y).saturating_add(i64::from(h));
            if x < 0 || y < 0 || right > i64::from(width) || bottom > i64::from(height) {
                let note = LabelNote {
                    kind: NoteKind::OutsideLabel,
                    detail,
                };
                if !notes.contains(&note) {
                    notes.push(note);
                }
            }
        }
        Label {
            width,
            height,
            dpi: self.config.dpi,
            copies,
            gap: self.gap,
            elements: self.elements.clone(),
            notes,
        }
    }
}

/// Builds the labels of a whole command list.
pub fn render_pplb(commands: &[PplbDecoded], config: LabelConfig) -> Vec<Label> {
    LabelBuilder::new(config).apply_all(commands)
}
