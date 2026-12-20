//! Incremental ZPL parser.
//!
//! A ZPL command is a prefix (`^` or `~`), a two-character name (`^A` has a
//! one-character name: the font follows it directly) and parameters that
//! run up to the next prefix. So, as with ESC/POS text runs, a command with
//! parameters is emitted only when the next prefix arrives or on
//! [`ZplParser::finish`], never because a `feed` call ended; the output never
//! depends on how the stream was split. Commands without parameters (`^XA`,
//! `^XZ`, `^FS`, `~HS`) are emitted as soon as their name is complete, so a
//! label closes and a status request is seen without waiting for more data.
//!
//! The printer ignores carriage returns and line feeds: they never reach
//! parameters or field data. Between commands they are kept in the bytes of
//! the next item (or of a final `lineBreaks` item), so the log stays
//! lossless. Other bytes between commands become `unknown` / `strayData`.
//!
//! Memory is bounded: parameters longer than [`MAX_PARAMS`] end their
//! command there (as `unsupported` for `^GF` and friends) and the rest, up
//! to the next prefix, is consumed as `skippedData` items of at most
//! [`MAX_PARAMS`] bytes.
//!
//! The parser decodes field data, so it tracks the `^CI` encoding and the
//! `^FH` indicator of the current field. Deliberate deviation: the prefix
//! changes `^CC`, `~CC`, `^CT` and `~CT` are logged as unsupported and the
//! prefixes stay `^` and `~`.

use super::command::{
    Code128Mode, Justification, LineColor, Orientation, ZplCommand, ZplDecoded, ZplUnknownReason,
};
use super::encoding::{ZplEncoding, unescape_hex};

/// Longest parameter list kept (and largest `skippedData` item): 64 KiB.
/// Field data is limited to 3072 bytes by the guide.
pub const MAX_PARAMS: usize = 1 << 16;

const CR: u8 = 0x0D;
const LF: u8 = 0x0A;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Between commands (only line breaks in `item`).
    Idle,
    /// Bytes that are not a command.
    Stray,
    /// After a prefix, reading the name.
    Name,
    /// Reading parameters.
    Params,
    /// Consuming the rest of oversized parameters.
    Skip,
}

/// Incremental ZPL parser, one per connection.
#[derive(Debug, Clone)]
pub struct ZplParser {
    state: State,
    /// Bytes of the item being read.
    item: Vec<u8>,
    /// Stream offset of `item[0]`.
    offset: u64,
    /// Bytes consumed so far.
    position: u64,
    prefix: u8,
    name: Vec<u8>,
    params: Vec<u8>,
    encoding: ZplEncoding,
    /// `^FH` indicator of the current field.
    hex: Option<u8>,
}

impl Default for ZplParser {
    fn default() -> Self {
        Self::new()
    }
}

fn is_prefix(b: u8) -> bool {
    b == b'^' || b == b'~'
}

fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Parameters split at commas, surrounding spaces removed.
fn split(params: &[u8]) -> Vec<&[u8]> {
    params
        .split(|&b| b == b',')
        .map(<[u8]>::trim_ascii)
        .collect()
}

fn number(piece: Option<&&[u8]>) -> Option<u32> {
    let piece = piece?;
    if piece.is_empty() || !piece.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(piece).ok()?.parse().ok()
}

fn first_byte(piece: Option<&&[u8]>) -> Option<u8> {
    piece.and_then(|p| p.first().copied())
}

fn yes_no(piece: Option<&&[u8]>, default: bool) -> bool {
    match first_byte(piece).map(|b| b.to_ascii_uppercase()) {
        Some(b'Y') => true,
        Some(b'N') => false,
        _ => default,
    }
}

fn justification(piece: Option<&&[u8]>) -> Option<Justification> {
    match first_byte(piece) {
        Some(b'0') => Some(Justification::Left),
        Some(b'1') => Some(Justification::Right),
        Some(b'2') => Some(Justification::Auto),
        _ => None,
    }
}

/// Known commands with no effect on the drawing.
const SETTINGS: &[&[u8]] = &[
    b"MD", b"PR", b"SD", b"MN", b"MT", b"MM", b"JM", b"JU", b"JZ", b"JA", b"JS", b"JT", b"MF",
    b"ML", b"MP", b"PH", b"PS", b"PP", b"MI", b"CO", b"CV", b"PA", b"PF", b"JB", b"KD", b"KL",
    b"SC", b"JC", b"JD", b"JE", b"JR", b"TA", b"PL",
];

/// Known commands whose effect is not simulated.
const UNSUPPORTED: &[&[u8]] = &[
    b"FB", b"FR", b"FP", b"FN", b"FV", b"FE", b"FC", b"FL", b"FM", b"SN", b"SF", b"GC", b"GD",
    b"GE", b"GF", b"GS", b"IM", b"IS", b"IL", b"ID", b"XG", b"XF", b"DF", b"DG", b"DY", b"DB",
    b"DE", b"DN", b"DS", b"DT", b"DU", b"EG", b"CC", b"CT", b"CD", b"CW", b"HF", b"HG", b"HV",
    b"HW", b"HY", b"HZ", b"HI", b"HM", b"HQ", b"HB", b"HD", b"HT", b"HU", b"HH", b"TB", b"TO",
    b"WC", b"WD", b"SL", b"SO", b"ST", b"SX", b"SZ", b"SE", b"SI", b"SP", b"SQ", b"SR", b"SS",
    b"LT", b"LS", b"XB", b"XS", b"ZZ", b"RO", b"WQ",
];

/// Settings whose default value is harmless but that change the drawing
/// otherwise: `^PO N`, `^PM N`, `^LR N`, `^MU D`.
fn conditional_setting(name: &[u8], params: &[u8]) -> Option<bool> {
    let first = params.trim_ascii().first().map(u8::to_ascii_uppercase);
    let harmless = match name {
        b"PO" | b"PM" | b"LR" => matches!(first, None | Some(b'N')),
        b"MU" => matches!(first, None | Some(b'D')),
        _ => return None,
    };
    Some(harmless)
}

impl ZplParser {
    /// A parser in the power-up state (`^CI0`).
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            item: Vec::new(),
            offset: 0,
            position: 0,
            prefix: b'^',
            name: Vec::with_capacity(2),
            params: Vec::new(),
            encoding: ZplEncoding::default(),
            hex: None,
        }
    }

    /// The `^CI` encoding in effect.
    pub fn encoding(&self) -> ZplEncoding {
        self.encoding
    }

    /// Bytes held for an item not emitted yet.
    pub fn pending_bytes(&self) -> usize {
        self.item.len()
    }

    /// Bytes fed so far (the stream offset of the next byte).
    pub fn bytes_consumed(&self) -> u64 {
        self.position
    }

    /// Parses more bytes; returns the items completed by them.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<ZplDecoded> {
        let mut out = Vec::new();
        for &b in bytes {
            self.step(b, &mut out);
            self.position = self.position.saturating_add(1);
        }
        out
    }

    /// End of the stream: emits whatever is pending.
    pub fn finish(&mut self) -> Vec<ZplDecoded> {
        let mut out = Vec::new();
        match self.state {
            State::Idle => {
                if !self.item.is_empty() {
                    self.emit(ZplCommand::LineBreaks, &mut out);
                }
            }
            State::Stray => self.emit_stray(&mut out),
            State::Name => {
                let text = lossy(&self.item).trim_ascii().to_owned();
                self.emit(
                    ZplCommand::Unknown {
                        reason: ZplUnknownReason::Incomplete,
                        text,
                    },
                    &mut out,
                );
            }
            State::Params => self.emit_command(&mut out),
            State::Skip => {
                if !self.item.is_empty() {
                    self.emit(ZplCommand::SkippedData, &mut out);
                }
            }
        }
        self.state = State::Idle;
        out
    }

    fn push(&mut self, b: u8) {
        if self.item.is_empty() {
            self.offset = self.position;
        }
        self.item.push(b);
    }

    fn emit(&mut self, command: ZplCommand, out: &mut Vec<ZplDecoded>) {
        out.push(ZplDecoded {
            offset: self.offset,
            bytes: std::mem::take(&mut self.item),
            command,
        });
    }

    fn emit_stray(&mut self, out: &mut Vec<ZplDecoded>) {
        let text = lossy(&self.item);
        self.emit(
            ZplCommand::Unknown {
                reason: ZplUnknownReason::StrayData,
                text,
            },
            out,
        );
    }

    fn start_command(&mut self, prefix: u8) {
        self.push(prefix);
        self.prefix = prefix;
        self.name.clear();
        self.params.clear();
        self.state = State::Name;
    }

    fn step(&mut self, b: u8, out: &mut Vec<ZplDecoded>) {
        let line_break = b == CR || b == LF;
        match self.state {
            State::Idle => {
                if is_prefix(b) {
                    self.start_command(b);
                } else {
                    self.push(b);
                    if !line_break {
                        self.state = State::Stray;
                    }
                }
            }
            State::Stray => {
                if is_prefix(b) {
                    self.emit_stray(out);
                    self.start_command(b);
                } else {
                    self.push(b);
                    if self.item.len() >= MAX_PARAMS {
                        self.emit_stray(out);
                    }
                }
            }
            State::Name => {
                if is_prefix(b) {
                    let text = lossy(&self.item).trim_ascii().to_owned();
                    self.emit(
                        ZplCommand::Unknown {
                            reason: ZplUnknownReason::UnknownCommand,
                            text,
                        },
                        out,
                    );
                    self.start_command(b);
                    return;
                }
                self.push(b);
                if line_break {
                    return;
                }
                self.name.push(b.to_ascii_uppercase());
                if self.prefix == b'^' && self.name.as_slice() == b"A" {
                    self.state = State::Params;
                } else if self.name.len() >= 2 {
                    if self.immediate() {
                        self.emit_command(out);
                        self.state = State::Idle;
                    } else {
                        self.state = State::Params;
                    }
                }
            }
            State::Params => {
                if is_prefix(b) {
                    self.emit_command(out);
                    self.start_command(b);
                } else {
                    self.push(b);
                    if !line_break {
                        self.params.push(b);
                        if self.params.len() >= MAX_PARAMS {
                            self.emit_command(out);
                            self.state = State::Skip;
                        }
                    }
                }
            }
            State::Skip => {
                if is_prefix(b) {
                    if !self.item.is_empty() {
                        self.emit(ZplCommand::SkippedData, out);
                    }
                    self.start_command(b);
                } else {
                    self.push(b);
                    if self.item.len() >= MAX_PARAMS {
                        self.emit(ZplCommand::SkippedData, out);
                    }
                }
            }
        }
    }

    /// Commands without parameters, emitted as soon as their name is read.
    fn immediate(&self) -> bool {
        matches!(
            (self.prefix, self.name.as_slice()),
            (b'^', b"XA" | b"XZ" | b"FS") | (b'~', b"HS")
        )
    }

    fn emit_command(&mut self, out: &mut Vec<ZplDecoded>) {
        let name = std::mem::take(&mut self.name);
        let params = std::mem::take(&mut self.params);
        let command = self.decode(&name, &params);
        self.emit(command, out);
    }

    fn label(&self, name: &[u8]) -> String {
        let mut s = String::with_capacity(3);
        s.push(char::from(self.prefix));
        s.push_str(&lossy(name));
        s
    }

    fn decode(&mut self, name: &[u8], params: &[u8]) -> ZplCommand {
        let p = split(params);
        match (self.prefix, name) {
            (b'^', b"XA") => {
                self.hex = None;
                ZplCommand::StartFormat
            }
            (b'^', b"XZ") => {
                self.hex = None;
                ZplCommand::EndFormat
            }
            (b'^', b"FS") => {
                self.hex = None;
                ZplCommand::FieldSeparator
            }
            (b'~', b"HS") => ZplCommand::HostStatus,
            (b'^', b"FX") => ZplCommand::Comment {
                text: lossy(params),
            },
            (b'^', b"FO") => ZplCommand::FieldOrigin {
                x: number(p.first()),
                y: number(p.get(1)),
                justification: justification(p.get(2)),
            },
            (b'^', b"FT") => ZplCommand::FieldTypeset {
                x: number(p.first()),
                y: number(p.get(1)),
                justification: justification(p.get(2)),
            },
            (b'^', b"FD") => {
                let bytes = match self.hex {
                    Some(indicator) => unescape_hex(params, indicator),
                    None => params.to_vec(),
                };
                ZplCommand::FieldData {
                    text: self.encoding.decode(&bytes),
                }
            }
            (b'^', b"FH") => {
                let indicator = params.first().copied().unwrap_or(b'_');
                self.hex = Some(indicator);
                ZplCommand::FieldHex {
                    indicator: lossy(&[indicator]),
                }
            }
            (b'^', b"FW") => ZplCommand::FieldOrientation {
                orientation: first_byte(p.first()).and_then(Orientation::from_byte),
            },
            (b'^', b"A") => self.decode_font(params),
            (b'^', b"CF") => ZplCommand::DefaultFont {
                font: first_byte(p.first()).map(|f| lossy(&[f.to_ascii_uppercase()])),
                height: number(p.get(1)),
                width: number(p.get(2)),
            },
            (b'^', b"CI") => {
                let value = number(p.first());
                let encoding = value.and_then(ZplEncoding::from_ci);
                if let Some(encoding) = encoding {
                    self.encoding = encoding;
                }
                ZplCommand::ChangeEncoding { value, encoding }
            }
            (b'^', b"PW") => ZplCommand::PrintWidth {
                dots: number(p.first()),
            },
            (b'^', b"LL") => ZplCommand::LabelLength {
                dots: number(p.first()),
            },
            (b'^', b"LH") => ZplCommand::LabelHome {
                x: number(p.first()),
                y: number(p.get(1)),
            },
            (b'^', b"PQ") => ZplCommand::PrintQuantity {
                quantity: number(p.first()),
            },
            (b'^', b"GB") => ZplCommand::GraphicBox {
                width: number(p.first()),
                height: number(p.get(1)),
                thickness: number(p.get(2)),
                color: match first_byte(p.get(3)).map(|b| b.to_ascii_uppercase()) {
                    Some(b'B') => Some(LineColor::Black),
                    Some(b'W') => Some(LineColor::White),
                    _ => None,
                },
                rounding: number(p.get(4)),
            },
            (b'^', b"BY") => ZplCommand::BarcodeDefaults {
                module_width: number(p.first()),
                ratio: p.get(1).filter(|r| !r.is_empty()).map(|r| lossy(r)),
                height: number(p.get(2)),
            },
            (b'^', b"BC") => ZplCommand::Code128 {
                orientation: first_byte(p.first()).and_then(Orientation::from_byte),
                height: number(p.get(1)),
                interpretation_line: yes_no(p.get(2), true),
                interpretation_above: yes_no(p.get(3), false),
                ucc_check_digit: yes_no(p.get(4), false),
                mode: match first_byte(p.get(5)).map(|b| b.to_ascii_uppercase()) {
                    Some(b'U') => Code128Mode::Ucc,
                    Some(b'A') => Code128Mode::Automatic,
                    Some(b'D') => Code128Mode::UccEan,
                    _ => Code128Mode::None,
                },
            },
            (_, name) => {
                let command = self.label(name);
                let params = lossy(params);
                if let Some(harmless) = conditional_setting(name, params.as_bytes()) {
                    if harmless {
                        ZplCommand::Setting { command, params }
                    } else {
                        ZplCommand::Unsupported { command, params }
                    }
                } else if SETTINGS.contains(&name) {
                    ZplCommand::Setting { command, params }
                } else if UNSUPPORTED.contains(&name)
                    || (self.prefix == b'^' && name.first() == Some(&b'B'))
                {
                    ZplCommand::Unsupported { command, params }
                } else {
                    let mut text = command;
                    text.push_str(&params);
                    ZplCommand::Unknown {
                        reason: ZplUnknownReason::UnknownCommand,
                        text,
                    }
                }
            }
        }
    }

    /// `^Afo,h,w`: the font follows `^A` directly, then the orientation.
    fn decode_font(&self, params: &[u8]) -> ZplCommand {
        let Some((&font, rest)) = params.split_first() else {
            return ZplCommand::Font {
                font: None,
                orientation: None,
                height: None,
                width: None,
            };
        };
        if font == b'@' {
            return ZplCommand::Unsupported {
                command: "^A@".to_owned(),
                params: lossy(rest),
            };
        }
        let p = split(rest);
        ZplCommand::Font {
            font: Some(lossy(&[font.to_ascii_uppercase()])),
            orientation: first_byte(p.first()).and_then(Orientation::from_byte),
            height: number(p.get(1)),
            width: number(p.get(2)),
        }
    }
}

/// Parses a whole stream.
pub fn parse_zpl(bytes: &[u8]) -> Vec<ZplDecoded> {
    let mut parser = ZplParser::new();
    let mut out = parser.feed(bytes);
    out.extend(parser.finish());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands(bytes: &[u8]) -> Vec<ZplCommand> {
        parse_zpl(bytes).into_iter().map(|d| d.command).collect()
    }

    #[test]
    fn lossless_and_split_independent() {
        let input: &[u8] = b"\r\n^XA\r\n^FO10,20^ADN,36,20^FDHi^FS junk^XZ\r\n";
        let whole = parse_zpl(input);
        let joined: Vec<u8> = whole.iter().flat_map(|d| d.bytes.clone()).collect();
        assert_eq!(joined, input);
        let mut parser = ZplParser::new();
        let mut bytewise = Vec::new();
        for &b in input {
            bytewise.extend(parser.feed(&[b]));
        }
        bytewise.extend(parser.finish());
        assert_eq!(whole, bytewise);
    }

    #[test]
    fn immediate_commands() {
        let mut parser = ZplParser::new();
        let out = parser.feed(b"^XA^FO1,2^XZ~HS");
        let names: Vec<_> = out.into_iter().map(|d| d.command).collect();
        assert_eq!(
            names,
            vec![
                ZplCommand::StartFormat,
                ZplCommand::FieldOrigin {
                    x: Some(1),
                    y: Some(2),
                    justification: None
                },
                ZplCommand::EndFormat,
                ZplCommand::HostStatus,
            ]
        );
        assert_eq!(parser.pending_bytes(), 0);
    }

    #[test]
    fn font_parameters() {
        assert_eq!(
            commands(b"^ADN,36,20^A0,,30^A"),
            vec![
                ZplCommand::Font {
                    font: Some("D".into()),
                    orientation: Some(Orientation::Normal),
                    height: Some(36),
                    width: Some(20)
                },
                ZplCommand::Font {
                    font: Some("0".into()),
                    orientation: None,
                    height: None,
                    width: Some(30)
                },
                ZplCommand::Font {
                    font: None,
                    orientation: None,
                    height: None,
                    width: None
                },
            ]
        );
    }

    #[test]
    fn oversized_parameters_are_skipped() {
        let mut input = b"^GFA,".to_vec();
        input.extend(std::iter::repeat_n(b'F', MAX_PARAMS * 2));
        input.extend_from_slice(b"^FS");
        let out = parse_zpl(&input);
        assert!(matches!(
            out.first().map(|d| &d.command),
            Some(ZplCommand::Unsupported { .. })
        ));
        assert!(out.iter().any(|d| d.command == ZplCommand::SkippedData));
        assert!(out.iter().all(|d| d.bytes.len() <= MAX_PARAMS + 4));
        let total: usize = out.iter().map(|d| d.bytes.len()).sum();
        assert_eq!(total, input.len());
    }
}
