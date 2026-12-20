//! Label model and builder: ZPL commands in, labels out.
//!
//! A label is a fixed area with elements positioned in dots: text (cells of
//! a bitmap font), boxes and barcodes. It is printed by `^XZ`; a format
//! still open when the stream ends is not printed (a real printer keeps
//! waiting for `^XZ`), and [`LabelBuilder::finish`] reports it.
//!
//! Rules from the Zebra guide:
//!
//! * `^FO` is the top-left corner of the field; `^FT` is the text baseline
//!   (left end), the base of a barcode or the bottom-left corner of a box.
//!   With justification 1 the position is the right edge. Both are relative
//!   to `^LH`. `^FT` without coordinates continues after the last text
//!   field.
//! * `^PW`, `^LL`, `^LH`, `^CF`, `^BY` and `^FW` are kept from one label to
//!   the next (the printer keeps them until power off; here, for the
//!   connection). `^LL` after the first `^FS` of a format applies to the
//!   next label. `^PW` is capped at the 104 mm printhead.
//! * `^PQ` is per format (copies); its other parameters are not simulated.
//! * Commands outside `^XA`...`^XZ` have no effect.
//! * `^GB`: thickness 1 by default; width and height default to the
//!   thickness and are at least the thickness.
//!
//! Deliberate choices where the guide is silent or the effect is not
//! simulated: a field with a rotated orientation, an unsupported modifier
//! (`^FB`, `^FR`, `^GF`, other symbologies...) or an undrawable barcode is
//! left out and reported in `notes`. Fonts other than A to H (the scalable
//! font 0, downloaded fonts) are drawn as fixed cells of the requested size
//! and flagged `approximate`. The `^BC` interpretation line uses the
//! field's `^A` font or, without one, the `^CF` font (flagged `approximate`:
//! the guide does not say), centred on the bars, 2 dots (3 at 300 dpi) away
//! from them. Barcodes taller than [`MAX_BARCODE_HEIGHT`] are
//! cut there.

use serde::{Deserialize, Serialize};

use super::code128;
use super::command::{Code128Mode, Justification, LineColor, Orientation, ZplCommand, ZplDecoded};
use super::fonts::{Dpi, bitmap_font, magnification};
use crate::barcode::code128_symbol;
use crate::bitmap::Bitmap;

/// Tallest barcode drawn, in dots.
pub const MAX_BARCODE_HEIGHT: u32 = 4096;

/// Longest label, in dots (`^LL` accepts up to 32000).
pub const MAX_LABEL_LENGTH: u32 = 32_000;

/// Label profile of the simulated printer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelConfig {
    /// Print resolution.
    pub dpi: Dpi,
    /// Label width in dots, until a format sends `^PW`.
    pub width: u32,
    /// Label length in dots, until a format sends `^LL`.
    pub height: u32,
}

impl Default for LabelConfig {
    /// 100 x 50 mm at 203 dpi.
    fn default() -> Self {
        Self::from_mm(Dpi::Dpi203, 100, 50)
    }
}

impl LabelConfig {
    /// A profile from millimetres, rounded down to whole dots.
    pub fn from_mm(dpi: Dpi, width_mm: u32, height_mm: u32) -> Self {
        Self {
            dpi,
            width: dpi.dots(width_mm).clamp(2, dpi.max_width()),
            height: dpi.dots(height_mm).clamp(1, MAX_LABEL_LENGTH),
        }
    }
}

/// A printed label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Label {
    /// Width in dots.
    pub width: u32,
    /// Length in dots.
    pub height: u32,
    pub dpi: Dpi,
    /// `^PQ` quantity (PPLB: labels x copies of `P`).
    pub copies: u32,
    /// Gap to the next label in dots, when the data sets it (PPLB `Q`);
    /// `None` uses the profile's gap. `0` is continuous media.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<u32>,
    /// In drawing order.
    pub elements: Vec<LabelElement>,
    /// What was left out or drawn approximately.
    pub notes: Vec<LabelNote>,
}

/// One thing on a label. Coordinates are dots from the label's top-left
/// corner and may be negative or past the edges (the drawing clips them).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum LabelElement {
    /// Text in fixed cells: character `i` occupies
    /// `[x + i * advance, x + i * advance + charWidth)` by
    /// `[y, y + charHeight)`.
    Text {
        x: i32,
        y: i32,
        /// Font name as sent (`A` to `H`, or `0`...).
        font: String,
        char_width: u32,
        char_height: u32,
        advance: u32,
        /// Baseline, from the top of the cell.
        baseline: u32,
        width: u32,
        height: u32,
        text: String,
        /// Not a resident bitmap font, or metrics scaled (E and H at
        /// 300 dpi): the glyphs and cells are an approximation.
        approximate: bool,
        /// White text on a black field covering `width` x `height` (PPLB
        /// `A` with `R`). Omitted when false.
        #[serde(default, skip_serializing_if = "is_false")]
        reverse: bool,
    },
    /// `^GB` box or line.
    Box {
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        thickness: u32,
        color: LineColor,
        /// 0 (square) to 8. Radius = rounding / 8 x shorter side / 2.
        rounding: u32,
    },
    /// A barcode bitmap: 1-bit rows, MSB first, standard base64 (the
    /// layout of the receipt `image` element).
    Barcode {
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        symbology: String,
        /// Field data as sent.
        value: String,
        data: String,
    },
}

/// Why something is missing or approximate on a label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoteKind {
    /// A field with orientation `R`, `I` or `B` was left out.
    Rotated,
    /// A field using a command that is not simulated was left out (field
    /// commands), or the label ignores it (other commands).
    Unsupported,
    /// A font other than the resident bitmap fonts, drawn approximately.
    ApproximateFont,
    /// Barcode data that cannot be encoded; the field was left out.
    InvalidBarcode,
    /// A barcode mode or option that is not simulated; left out.
    BarcodeOption,
    /// An element crosses the label edge and is clipped.
    OutsideLabel,
}

/// A note about a label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelNote {
    pub kind: NoteKind,
    /// The command, field data or element concerned.
    pub detail: String,
}

/// A format the stream left open (no `^XZ`): not printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncompleteFormat {
    /// Elements it would have had.
    pub elements: u32,
}

#[derive(Debug, Clone, Copy)]
struct FontRequest {
    font: Option<u8>,
    orientation: Option<Orientation>,
    height: Option<u32>,
    width: Option<u32>,
}

#[derive(Debug, Clone, Copy)]
struct Position {
    x: i64,
    y: i64,
    typeset: bool,
    right: bool,
}

#[derive(Debug, Clone, Copy)]
struct BoxRequest {
    width: Option<u32>,
    height: Option<u32>,
    thickness: Option<u32>,
    color: Option<LineColor>,
    rounding: Option<u32>,
}

#[derive(Debug, Clone, Copy)]
struct Code128Request {
    orientation: Option<Orientation>,
    height: Option<u32>,
    interpretation_line: bool,
    interpretation_above: bool,
    ucc_check_digit: bool,
    mode: Code128Mode,
}

#[derive(Debug, Clone, Default)]
struct Field {
    position: Option<Position>,
    font: Option<FontRequest>,
    graphic: Option<BoxRequest>,
    barcode: Option<Code128Request>,
    data: Option<String>,
    unsupported: Option<String>,
}

impl Field {
    fn has_content(&self) -> bool {
        self.graphic.is_some()
            || self.barcode.is_some()
            || self.data.is_some()
            || self.unsupported.is_some()
    }
}

/// Text cell metrics after magnification.
#[derive(Debug, Clone, Copy)]
struct Metrics {
    char_width: u32,
    char_height: u32,
    gap: u32,
    baseline: u32,
    approximate: bool,
}

/// Field-level commands: they modify the field they belong to.
const FIELD_COMMANDS: &[&str] = &[
    "^FB", "^FR", "^FP", "^FN", "^FV", "^FE", "^FC", "^FL", "^FM", "^SN", "^SF", "^GC", "^GD",
    "^GE", "^GF", "^GS", "^IM", "^XG", "^A@", "^TB",
];

/// Builds labels from ZPL commands, one per connection.
#[derive(Debug, Clone)]
pub struct LabelBuilder {
    config: LabelConfig,
    // Kept between labels.
    print_width: Option<u32>,
    label_length: Option<u32>,
    next_length: Option<u32>,
    home: (i64, i64),
    default_font: u8,
    default_height: Option<u32>,
    default_width: Option<u32>,
    module_width: u32,
    barcode_height: u32,
    orientation: Orientation,
    // Current format.
    open: bool,
    separated: bool,
    copies: u32,
    elements: Vec<LabelElement>,
    notes: Vec<LabelNote>,
    field: Field,
    /// Where `^FT` without coordinates continues: after the last text.
    next_typeset: Option<(i64, i64)>,
}

impl LabelBuilder {
    /// A builder in the power-up state (`^CF A,9,5`, `^BY 2,3.0,10`).
    pub fn new(config: LabelConfig) -> Self {
        Self {
            config,
            print_width: None,
            label_length: None,
            next_length: None,
            home: (0, 0),
            default_font: b'A',
            default_height: Some(9),
            default_width: Some(5),
            module_width: 2,
            barcode_height: 10,
            orientation: Orientation::Normal,
            open: false,
            separated: false,
            copies: 1,
            elements: Vec::new(),
            notes: Vec::new(),
            field: Field::default(),
            next_typeset: None,
        }
    }

    pub fn config(&self) -> LabelConfig {
        self.config
    }

    /// Profile for labels printed from now on (`^PW` and `^LL` still win).
    pub fn set_config(&mut self, config: LabelConfig) {
        self.config = config;
    }

    /// Whether a format is open (`^XA` without its `^XZ` yet).
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Length of the next label in dots: the last `^LL`, or the profile's.
    pub fn label_length(&self) -> u32 {
        self.label_length.unwrap_or(self.config.height).max(1)
    }

    /// Every command of a batch; the labels printed, in order.
    pub fn apply_all(&mut self, batch: &[ZplDecoded]) -> Vec<Label> {
        batch
            .iter()
            .filter_map(|d| self.apply(&d.command))
            .collect()
    }

    /// End of the stream: a format still open is discarded.
    pub fn finish(&mut self) -> Option<IncompleteFormat> {
        if !self.open {
            return None;
        }
        self.end_field();
        let elements = u32::try_from(self.elements.len()).unwrap_or(u32::MAX);
        self.open = false;
        self.elements.clear();
        self.notes.clear();
        Some(IncompleteFormat { elements })
    }

    /// One command; `^XZ` returns the printed label.
    pub fn apply(&mut self, command: &ZplCommand) -> Option<Label> {
        if let ZplCommand::StartFormat = command {
            if !self.open {
                self.start_format();
            }
            return None;
        }
        if !self.open {
            return None;
        }
        match command {
            ZplCommand::EndFormat => return Some(self.end_format()),
            ZplCommand::FieldOrigin {
                x,
                y,
                justification,
            } => {
                self.set_position(*x, *y, *justification, false);
            }
            ZplCommand::FieldTypeset {
                x,
                y,
                justification,
            } => {
                self.set_position(*x, *y, *justification, true);
            }
            ZplCommand::FieldData { text } => self.field.data = Some(text.clone()),
            ZplCommand::FieldSeparator => {
                self.end_field();
                self.separated = true;
            }
            ZplCommand::FieldOrientation {
                orientation: Some(o),
            } => self.orientation = *o,
            ZplCommand::Font {
                font,
                orientation,
                height,
                width,
            } => {
                self.field.font = Some(FontRequest {
                    font: font.as_ref().and_then(|f| f.bytes().next()),
                    orientation: *orientation,
                    height: height.filter(|&h| h > 0),
                    width: width.filter(|&w| w > 0),
                });
            }
            ZplCommand::DefaultFont {
                font,
                height,
                width,
            } => {
                if let Some(f) = font.as_ref().and_then(|f| f.bytes().next()) {
                    self.default_font = f;
                }
                let height = height.filter(|&h| h > 0);
                let width = width.filter(|&w| w > 0);
                if height.is_some() || width.is_some() {
                    self.default_height = height;
                    self.default_width = width;
                }
            }
            ZplCommand::PrintWidth { dots: Some(dots) } if *dots >= 2 => {
                self.print_width = Some(*dots);
            }
            ZplCommand::LabelLength { dots: Some(dots) } if *dots >= 1 => {
                let dots = (*dots).min(MAX_LABEL_LENGTH);
                if self.separated {
                    self.next_length = Some(dots);
                } else {
                    self.label_length = Some(dots);
                }
            }
            ZplCommand::LabelHome { x, y } => {
                self.home = (i64::from(x.unwrap_or(0)), i64::from(y.unwrap_or(0)));
            }
            ZplCommand::PrintQuantity { quantity } => {
                self.copies = quantity
                    .filter(|q| (1..=99_999_999).contains(q))
                    .unwrap_or(1);
            }
            ZplCommand::GraphicBox {
                width,
                height,
                thickness,
                color,
                rounding,
            } => {
                self.field.graphic = Some(BoxRequest {
                    width: *width,
                    height: *height,
                    thickness: *thickness,
                    color: *color,
                    rounding: *rounding,
                });
            }
            ZplCommand::BarcodeDefaults {
                module_width,
                height,
                ..
            } => {
                if let Some(w) = module_width.filter(|w| (1..=10).contains(w)) {
                    self.module_width = w;
                }
                if let Some(h) = height.filter(|&h| h >= 1) {
                    self.barcode_height = h;
                }
            }
            ZplCommand::Code128 {
                orientation,
                height,
                interpretation_line,
                interpretation_above,
                ucc_check_digit,
                mode,
            } => {
                self.field.barcode = Some(Code128Request {
                    orientation: *orientation,
                    height: height.filter(|&h| h >= 1),
                    interpretation_line: *interpretation_line,
                    interpretation_above: *interpretation_above,
                    ucc_check_digit: *ucc_check_digit,
                    mode: *mode,
                });
            }
            ZplCommand::Unsupported { command, .. } => {
                let in_field = self.field.position.is_some() || self.field.has_content();
                let field_command = in_field && FIELD_COMMANDS.contains(&command.as_str());
                if field_command || command.starts_with("^B") {
                    self.field.unsupported = Some(command.clone());
                } else {
                    self.note(NoteKind::Unsupported, command.clone());
                }
            }
            _ => {}
        }
        None
    }

    fn note(&mut self, kind: NoteKind, detail: String) {
        self.notes.push(LabelNote { kind, detail });
    }

    fn start_format(&mut self) {
        self.open = true;
        self.separated = false;
        self.copies = 1;
        self.elements.clear();
        self.notes.clear();
        self.field = Field::default();
        self.next_typeset = None;
        if let Some(length) = self.next_length.take() {
            self.label_length = Some(length);
        }
    }

    fn end_format(&mut self) -> Label {
        self.end_field();
        self.open = false;
        let dpi = self.config.dpi;
        let width = self
            .print_width
            .unwrap_or(self.config.width)
            .clamp(2, dpi.max_width());
        let height = self.label_length.unwrap_or(self.config.height).max(1);
        let elements = std::mem::take(&mut self.elements);
        let mut notes = std::mem::take(&mut self.notes);
        for element in &elements {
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
                } => (*x, *y, *width, *height, format!("^GB {width},{height}")),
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
                notes.push(LabelNote {
                    kind: NoteKind::OutsideLabel,
                    detail,
                });
            }
        }
        Label {
            width,
            height,
            dpi,
            copies: self.copies,
            gap: None,
            elements,
            notes,
        }
    }

    fn set_position(
        &mut self,
        x: Option<u32>,
        y: Option<u32>,
        justification: Option<Justification>,
        typeset: bool,
    ) {
        if self.field.has_content() {
            // A new field without `^FS` for the previous one.
            self.end_field();
        }
        let (x, y) = match (typeset, x, y, self.next_typeset) {
            (true, None, None, Some((nx, ny))) => (nx, ny),
            (true, x, y, Some((nx, ny))) => (
                x.map_or(nx, |x| i64::from(x).saturating_add(self.home.0)),
                y.map_or(ny, |y| i64::from(y).saturating_add(self.home.1)),
            ),
            (_, x, y, _) => (
                i64::from(x.unwrap_or(0)).saturating_add(self.home.0),
                i64::from(y.unwrap_or(0)).saturating_add(self.home.1),
            ),
        };
        self.field.position = Some(Position {
            x,
            y,
            typeset,
            right: justification == Some(Justification::Right),
        });
    }

    fn metrics(&mut self, request: Option<FontRequest>) -> (u8, Metrics) {
        let font = request.and_then(|r| r.font).unwrap_or(self.default_font);
        let (height, width) = match request {
            Some(r) if r.height.is_some() || r.width.is_some() => (r.height, r.width),
            _ => (self.default_height, self.default_width),
        };
        if let Some(matrix) = bitmap_font(font, self.config.dpi) {
            let (mh, mw) = magnification(matrix, height, width);
            let metrics = Metrics {
                char_width: matrix.width.saturating_mul(mw),
                char_height: matrix.height.saturating_mul(mh),
                gap: matrix.gap.saturating_mul(mw),
                baseline: matrix.baseline.saturating_mul(mh),
                approximate: matrix.approximate,
            };
            return (font, metrics);
        }
        // Scalable or downloaded font: fixed cells of the requested size
        // (font 0 defaults to 15 x 12).
        let h = height.unwrap_or(15).clamp(1, 32_000);
        let w = width
            .unwrap_or(if height.is_some() { h } else { 12 })
            .clamp(1, 32_000);
        let metrics = Metrics {
            char_width: w,
            char_height: h,
            gap: 0,
            baseline: h.saturating_mul(3) / 4,
            approximate: true,
        };
        (font, metrics)
    }

    fn end_field(&mut self) {
        let field = std::mem::take(&mut self.field);
        if !field.has_content() {
            return;
        }
        let position = field.position.unwrap_or(Position {
            x: self.home.0,
            y: self.home.1,
            typeset: false,
            right: false,
        });
        if let Some(command) = field.unsupported {
            self.note(NoteKind::Unsupported, command);
            return;
        }
        if let Some(request) = field.graphic {
            self.add_box(position, request);
        } else if let Some(request) = field.barcode {
            let data = field.data.unwrap_or_default();
            self.add_barcode(position, request, field.font, &data);
        } else if let Some(text) = field.data {
            let orientation = field
                .font
                .and_then(|f| f.orientation)
                .unwrap_or(self.orientation);
            if orientation != Orientation::Normal {
                self.note(NoteKind::Rotated, text);
                return;
            }
            self.add_text(position, field.font, text);
        }
    }

    fn add_box(&mut self, position: Position, request: BoxRequest) {
        let thickness = request.thickness.unwrap_or(1).clamp(1, 32_000);
        let width = request.width.unwrap_or(thickness).clamp(thickness, 32_000);
        let height = request.height.unwrap_or(thickness).clamp(thickness, 32_000);
        let x = if position.right {
            position.x.saturating_sub(i64::from(width))
        } else {
            position.x
        };
        let y = if position.typeset {
            position.y.saturating_sub(i64::from(height))
        } else {
            position.y
        };
        self.elements.push(LabelElement::Box {
            x: clamp_i32(x),
            y: clamp_i32(y),
            width,
            height,
            thickness,
            color: request.color.unwrap_or_default(),
            rounding: request.rounding.filter(|r| *r <= 8).unwrap_or(0),
        });
    }

    /// Places a text field; returns its left edge and top.
    fn place_text(
        &mut self,
        position: Position,
        font: Option<FontRequest>,
        text: &str,
    ) -> (i64, i64, u8, Metrics, u32) {
        let (font, metrics) = self.metrics(font);
        let count = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
        let advance = metrics.char_width.saturating_add(metrics.gap);
        let width = advance.saturating_mul(count).saturating_sub(metrics.gap);
        let x = if position.right {
            position.x.saturating_sub(i64::from(width))
        } else {
            position.x
        };
        let y = if position.typeset {
            position.y.saturating_sub(i64::from(metrics.baseline))
        } else {
            position.y
        };
        (x, y, font, metrics, width)
    }

    fn push_text(&mut self, x: i64, y: i64, font: u8, metrics: Metrics, width: u32, text: String) {
        if metrics.approximate && !text.is_empty() {
            self.note(NoteKind::ApproximateFont, char::from(font).to_string());
        }
        self.elements.push(LabelElement::Text {
            x: clamp_i32(x),
            y: clamp_i32(y),
            font: char::from(font).to_string(),
            char_width: metrics.char_width,
            char_height: metrics.char_height,
            advance: metrics.char_width.saturating_add(metrics.gap),
            baseline: metrics.baseline,
            width,
            height: metrics.char_height,
            text,
            approximate: metrics.approximate,
            reverse: false,
        });
    }

    fn add_text(&mut self, position: Position, font: Option<FontRequest>, text: String) {
        if text.is_empty() {
            return;
        }
        let (x, y, font_name, metrics, width) = self.place_text(position, font, &text);
        let count = i64::try_from(text.chars().count()).unwrap_or(i64::MAX);
        let advance = i64::from(metrics.char_width.saturating_add(metrics.gap));
        self.next_typeset = Some((
            x.saturating_add(advance.saturating_mul(count)),
            y.saturating_add(i64::from(metrics.baseline)),
        ));
        self.push_text(x, y, font_name, metrics, width, text);
    }

    fn add_barcode(
        &mut self,
        position: Position,
        request: Code128Request,
        font: Option<FontRequest>,
        data: &str,
    ) {
        let orientation = request.orientation.unwrap_or(self.orientation);
        if orientation != Orientation::Normal {
            self.note(NoteKind::Rotated, data.to_owned());
            return;
        }
        if request.ucc_check_digit || matches!(request.mode, Code128Mode::Ucc | Code128Mode::UccEan)
        {
            self.note(NoteKind::BarcodeOption, data.to_owned());
            return;
        }
        // Field data was decoded for display; Code 128 takes ASCII bytes.
        let bytes: Vec<u8> = data
            .chars()
            .filter_map(|c| u8::try_from(c).ok())
            .filter(u8::is_ascii)
            .collect();
        let Some(encoded) = code128::encode(&bytes, request.mode) else {
            self.note(NoteKind::InvalidBarcode, data.to_owned());
            return;
        };
        let symbol = code128_symbol(encoded.values, encoded.text);
        let row = symbol.row(self.module_width);
        let width = u32::try_from(row.len()).unwrap_or(u32::MAX);
        let height = request
            .height
            .unwrap_or(self.barcode_height)
            .clamp(1, MAX_BARCODE_HEIGHT);
        let mut bitmap = Bitmap::new(width, height);
        for (col, black) in (0_u32..).zip(&row) {
            if *black {
                bitmap.set(col, 0);
            }
        }
        for r in 1..height {
            bitmap.copy_row(0, r);
        }

        let text = request
            .interpretation_line
            .then_some(symbol.hri)
            .filter(|t| !t.is_empty());
        let gap = i64::from(self.config.dpi.dots_per_mm() / 4);
        let text_metrics = text.as_ref().map(|t| {
            let at = Position {
                x: 0,
                y: 0,
                typeset: false,
                right: false,
            };
            self.place_text(at, font, t)
        });
        let text_height = text_metrics.map_or(0, |(_, _, _, m, _)| i64::from(m.char_height));

        let left = if position.right {
            position.x.saturating_sub(i64::from(width))
        } else {
            position.x
        };
        let bars_top = if position.typeset {
            position.y.saturating_sub(i64::from(height))
        } else if request.interpretation_above && text.is_some() {
            position.y.saturating_add(text_height).saturating_add(gap)
        } else {
            position.y
        };
        self.elements.push(LabelElement::Barcode {
            x: clamp_i32(left),
            y: clamp_i32(bars_top),
            width,
            height,
            symbology: "code128".to_owned(),
            value: data.to_owned(),
            data: bitmap.to_base64(),
        });
        if let (Some(text), Some((_, _, font_name, mut metrics, text_width))) = (text, text_metrics)
        {
            // The guide does not say which font the line uses without a
            // `^A` in the field: the `^CF` font is a guess.
            let guessed = font.is_none() && !metrics.approximate;
            let text_x =
                left.saturating_add((i64::from(width).saturating_sub(i64::from(text_width))) / 2);
            let text_y = if request.interpretation_above {
                bars_top.saturating_sub(gap).saturating_sub(text_height)
            } else {
                bars_top
                    .saturating_add(i64::from(height))
                    .saturating_add(gap)
            };
            if guessed {
                // Flag the element without a note on every barcode.
                metrics.approximate = false;
                self.push_text(text_x, text_y, font_name, metrics, text_width, text);
                if let Some(LabelElement::Text { approximate, .. }) = self.elements.last_mut() {
                    *approximate = true;
                }
            } else {
                self.push_text(text_x, text_y, font_name, metrics, text_width, text);
            }
        }
    }
}

// serde's `skip_serializing_if` passes a reference.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(value: &bool) -> bool {
    !*value
}

pub(crate) fn clamp_i32(v: i64) -> i32 {
    i32::try_from(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0)
}

/// Everything a whole stream printed.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZplRender {
    pub labels: Vec<Label>,
    /// A format left open at the end (not printed).
    pub incomplete: Option<IncompleteFormat>,
}

/// Builds the labels of a whole command list.
pub fn render_zpl(commands: &[ZplDecoded], config: LabelConfig) -> ZplRender {
    let mut builder = LabelBuilder::new(config);
    let labels = builder.apply_all(commands);
    ZplRender {
        labels,
        incomplete: builder.finish(),
    }
}
