//! Incremental PPLB parser.
//!
//! Sources: Elgin's "BPLB Manual de programação" rev. 3.0 (the PPLB of the
//! Elgin L42: command list and parameters) and, where it is silent, Zebra's
//! EPL Programming Guide 14245L-003 (Argox describes PPLB as compatible
//! with Eltron's language).
//!
//! Every command is one line ended by a line feed ("Ao final de cada linha
//! de comando, sempre deve haver o caractere LF"); a carriage return before
//! it is ignored. Commands are case sensitive (`q` and `Q`, `b` and `B`).
//! A command is emitted only when its line feed arrives; at
//! [`PplbParser::finish`] a line without one becomes `unknown` /
//! `incomplete` (the printer does not run it). Blank lines belong to the
//! next item, or to a final `blankLines` item, so the log is lossless.
//!
//! Parameters are separated by commas outside double quotes. Inside quotes
//! a backslash makes the next character literal (`\"` is a quote, `\\` a
//! backslash; EPL guide, `A` and `B`). Quoted text is decoded with the code
//! page selected by `I` (default CP437, `I8,0`); the parser tracks it.
//!
//! `GW` (binary raster) carries `p3 x p4` bytes right after its fourth
//! comma, line feeds included; they belong to the `GW` item. A `GW` whose
//! data would exceed [`MAX_GRAPHIC`] is read as an ordinary line (its data
//! then shows up as `unknown` lines). Memory is bounded by [`MAX_LINE`] and
//! [`MAX_GRAPHIC`].

use super::command::{LineMode, PplbCommand, PplbDecoded, PplbUnknownReason};
use crate::CodePage;

/// Longest line kept: 64 KiB. A longer one is cut there as `unknown` /
/// `lineTooLong`.
pub const MAX_LINE: usize = 1 << 16;

/// Largest `GW` raster read as one item: 1 MiB (an 832 x 10000 dot image).
pub const MAX_GRAPHIC: u64 = 1 << 20;

const CR: u8 = 0x0D;
const LF: u8 = 0x0A;
const QUOTE: u8 = b'"';
const BACKSLASH: u8 = b'\\';

/// Commands with a two-letter name, tried before the one-letter ones.
const TWO_LETTER_SETTINGS: &[&[u8]] = &[b"JF", b"JB"];
const TWO_LETTER_UNSUPPORTED: &[&[u8]] = &[
    b"LS", b"PA", b"GW", b"GG", b"GM", b"GK", b"GI", b"FS", b"FE", b"FR", b"FK", b"FI", b"EI",
    b"EK", b"ES", b"UQ", b"UN", b"UE", b"UI",
];
const ONE_LETTER_SETTINGS: &[u8] = b"DSOZY";
const ONE_LETTER_UNSUPPORTED: &[u8] = b"bCVU?";

/// Incremental PPLB parser, one per connection.
#[derive(Debug, Clone)]
pub struct PplbParser {
    /// Bytes received and not yet emitted.
    buffer: Vec<u8>,
    /// Stream offset of `buffer[0]`.
    offset: u64,
    encoding: CodePage,
}

impl Default for PplbParser {
    fn default() -> Self {
        Self::new()
    }
}

impl PplbParser {
    pub fn new() -> Self {
        Self {
            buffer: Vec::new(),
            offset: 0,
            encoding: CodePage::Cp437,
        }
    }

    /// The code page used for text from now on.
    pub fn encoding(&self) -> CodePage {
        self.encoding
    }

    /// Bytes received but not yet part of an emitted item.
    pub fn pending_bytes(&self) -> usize {
        self.buffer.len()
    }

    /// Total bytes received.
    pub fn bytes_consumed(&self) -> u64 {
        let pending = u64::try_from(self.buffer.len()).unwrap_or(u64::MAX);
        self.offset.saturating_add(pending)
    }

    /// Parses one socket read; returns the commands it completed.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<PplbDecoded> {
        self.buffer.extend_from_slice(bytes);
        self.drain(false)
    }

    /// Ends the stream: whatever is pending becomes items.
    pub fn finish(&mut self) -> Vec<PplbDecoded> {
        self.drain(true)
    }

    fn drain(&mut self, last: bool) -> Vec<PplbDecoded> {
        let mut out = Vec::new();
        while let Some((len, command)) = self.next_item(last) {
            let len = len.min(self.buffer.len());
            let bytes: Vec<u8> = self.buffer.drain(..len).collect();
            if let PplbCommand::CodePage {
                encoding: Some(encoding),
                ..
            } = &command
            {
                self.encoding = *encoding;
            }
            let offset = self.offset;
            self.offset = offset.saturating_add(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
            out.push(PplbDecoded {
                offset,
                bytes,
                command,
            });
        }
        out
    }

    /// Length and meaning of the next complete item, if any.
    fn next_item(&self, last: bool) -> Option<(usize, PplbCommand)> {
        let buf = self.buffer.as_slice();
        if buf.is_empty() {
            return None;
        }
        let lead = buf.iter().take_while(|&&b| b == CR || b == LF).count();
        let rest = buf.get(lead..).unwrap_or_default();
        if rest.is_empty() {
            return last.then_some((buf.len(), PplbCommand::BlankLines));
        }
        if rest.starts_with(b"GW")
            && let Some(item) = Self::graphic(lead, rest, last)
        {
            return item;
        }
        match rest.iter().position(|&b| b == LF) {
            Some(lf) => {
                let line = rest.get(..lf).unwrap_or_default();
                let line = line.strip_suffix(&[CR]).unwrap_or(line);
                let len = lead.saturating_add(lf).saturating_add(1);
                Some((len, self.decode(line)))
            }
            None if rest.len() > MAX_LINE => Some((
                lead.saturating_add(MAX_LINE),
                PplbCommand::Unknown {
                    reason: PplbUnknownReason::LineTooLong,
                },
            )),
            None if last => Some((
                buf.len(),
                PplbCommand::Unknown {
                    reason: PplbUnknownReason::Incomplete,
                },
            )),
            None => None,
        }
    }

    /// A `GW` item with its binary data. `None`: not a well-formed `GW`
    /// header, read it as a line. `Some(None)`: wait for more bytes.
    #[allow(clippy::option_option)]
    fn graphic(lead: usize, rest: &[u8], last: bool) -> Option<Option<(usize, PplbCommand)>> {
        // `GWp1,p2,p3,p4,` then the data.
        let mut commas = rest.iter().enumerate().filter(|(_, b)| **b == b',');
        let fourth = commas.nth(3).map(|(i, _)| i);
        let Some(fourth) = fourth else {
            // Still reading the header?
            let header_done = rest.contains(&LF) || rest.len() > 64 || last;
            return if header_done { None } else { Some(None) };
        };
        let header = rest.get(2..fourth).unwrap_or_default();
        if header.contains(&LF) {
            return None;
        }
        let params = split_params(header);
        let row_bytes = params.get(2).and_then(|t| number(t))?;
        let rows = params.get(3).and_then(|t| number(t))?;
        let size = u64::from(row_bytes).saturating_mul(u64::from(rows));
        if size > MAX_GRAPHIC {
            return None;
        }
        let size = usize::try_from(size).ok()?;
        let data_end = fourth.saturating_add(1).saturating_add(size);
        if rest.len() < data_end {
            return Some(if last {
                Some((
                    lead.saturating_add(rest.len()),
                    PplbCommand::Unknown {
                        reason: PplbUnknownReason::Incomplete,
                    },
                ))
            } else {
                None
            });
        }
        // The line feed after the data (anything before it is ignored).
        let tail = rest.get(data_end..).unwrap_or_default();
        let end = match tail.iter().position(|&b| b == LF) {
            Some(lf) => data_end.saturating_add(lf).saturating_add(1),
            None if last || tail.len() > MAX_LINE => rest.len(),
            None => return Some(None),
        };
        Some(Some((
            lead.saturating_add(end),
            PplbCommand::Unsupported {
                name: "GW".to_owned(),
            },
        )))
    }

    /// Meaning of one line (without its line break).
    fn decode(&self, line: &[u8]) -> PplbCommand {
        if line.iter().all(|b| b.is_ascii_whitespace()) {
            return PplbCommand::BlankLines;
        }
        if let Some(text) = line.strip_prefix(b";") {
            return PplbCommand::Comment {
                text: self.encoding.decode(text),
            };
        }
        if line.starts_with(b"^") {
            return unsupported("^ee");
        }
        let two = line.get(..2).unwrap_or_default();
        let after_two = line.get(2..).unwrap_or_default();
        match two {
            b"LO" => return line_command(LineMode::Black, after_two),
            b"LW" => return line_command(LineMode::White, after_two),
            b"LE" => return line_command(LineMode::Xor, after_two),
            _ => {}
        }
        if TWO_LETTER_SETTINGS.contains(&two) {
            return PplbCommand::Setting {
                name: String::from_utf8_lossy(two).into_owned(),
                value: String::from_utf8_lossy(after_two).trim().to_owned(),
            };
        }
        if TWO_LETTER_UNSUPPORTED.contains(&two) {
            return unsupported(&String::from_utf8_lossy(two));
        }
        let Some((&name, args)) = line.split_first() else {
            return unknown();
        };
        let params = split_params(args);
        let num = |i: usize| params.get(i).and_then(|t| number(t));
        match name {
            b'N' if args.iter().all(u8::is_ascii_whitespace) => PplbCommand::ClearBuffer,
            b'P' => PplbCommand::Print {
                labels: num(0),
                copies: num(1),
            },
            b'q' => PplbCommand::LabelWidth { width: num(0) },
            b'Q' => {
                let media = params.get(1).map_or(&b""[..], |t| trim(t));
                let black_mark = media.strip_prefix(b"B");
                PplbCommand::FormLength {
                    length: num(0),
                    gap: if black_mark.is_some() {
                        None
                    } else {
                        number(media)
                    },
                    black_mark: black_mark.and_then(number),
                    offset: params.get(2).and_then(|t| signed(t)),
                }
            }
            b'R' => PplbCommand::ReferencePoint {
                x: num(0),
                y: num(1),
            },
            b'A' => {
                let (text, variables) = self.data(&params, 7);
                PplbCommand::TextField {
                    x: num(0),
                    y: num(1),
                    rotation: num(2),
                    font: token_string(params.get(3)),
                    horizontal: num(4),
                    vertical: num(5),
                    reverse: params.get(6).is_some_and(|t| trim(t) == b"R"),
                    text,
                    variables,
                }
            }
            b'B' => {
                let (text, variables) = self.data(&params, 8);
                PplbCommand::Barcode {
                    x: num(0),
                    y: num(1),
                    rotation: num(2),
                    symbology: token_string(params.get(3)),
                    narrow: num(4),
                    wide: num(5),
                    height: num(6),
                    readable: params.get(7).is_some_and(|t| trim(t) == b"B"),
                    text,
                    variables,
                }
            }
            b'I' => {
                let bits = num(0);
                let page = token_string(params.get(1));
                let encoding = match (bits, page.as_str()) {
                    (Some(8) | None, "0") => Some(CodePage::Cp437),
                    (Some(8) | None, "1") => Some(CodePage::Cp850),
                    (Some(8) | None, "3") => Some(CodePage::Cp860),
                    (Some(8) | None, "A") => Some(CodePage::Windows1252),
                    _ => None,
                };
                PplbCommand::CodePage {
                    bits,
                    page,
                    country: params
                        .get(2)
                        .map(|t| String::from_utf8_lossy(trim(t)).into_owned()),
                    encoding,
                }
            }
            b'X' => PplbCommand::Box {
                x: num(0),
                y: num(1),
                thickness: num(2),
                x_end: num(3),
                y_end: num(4),
            },
            _ if ONE_LETTER_SETTINGS.contains(&name) => PplbCommand::Setting {
                name: char::from(name).to_string(),
                value: String::from_utf8_lossy(args).trim().to_owned(),
            },
            _ if ONE_LETTER_UNSUPPORTED.contains(&name) => {
                unsupported(&char::from(name).to_string())
            }
            _ => unknown(),
        }
    }

    /// The data field starting at parameter `index` (commas outside quotes
    /// split it into several parameters; they are part of it).
    fn data(&self, params: &[&[u8]], index: usize) -> (Option<String>, bool) {
        let parts = params.get(index..).unwrap_or_default();
        let mut literal = Vec::new();
        let mut quoted = false;
        let mut variables = false;
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                // A comma outside quotes: part of a variable expression.
                variables = true;
            }
            let mut rest = *part;
            while let Some((&b, tail)) = rest.split_first() {
                rest = tail;
                if b != QUOTE {
                    if !b.is_ascii_whitespace() {
                        variables = true;
                    }
                    continue;
                }
                quoted = true;
                while let Some((&c, tail)) = rest.split_first() {
                    rest = tail;
                    match c {
                        QUOTE => break,
                        BACKSLASH => {
                            if let Some((&next, tail)) = rest.split_first() {
                                literal.push(next);
                                rest = tail;
                            }
                        }
                        _ => literal.push(c),
                    }
                }
            }
        }
        let text = quoted.then(|| self.encoding.decode(&literal));
        (text, variables)
    }
}

/// Splits parameters at commas outside double quotes (a backslash inside
/// quotes escapes the next byte).
fn split_params(args: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut start = 0_usize;
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, &b) in args.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        match b {
            BACKSLASH if in_quotes => escaped = true,
            QUOTE => in_quotes = !in_quotes,
            b',' if !in_quotes => {
                out.push(args.get(start..i).unwrap_or_default());
                start = i.saturating_add(1);
            }
            _ => {}
        }
    }
    out.push(args.get(start..).unwrap_or_default());
    out
}

fn trim(token: &[u8]) -> &[u8] {
    token.trim_ascii()
}

fn number(token: &[u8]) -> Option<u32> {
    let t = trim(token);
    if t.is_empty() || !t.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(t).ok()?.parse().ok()
}

fn signed(token: &[u8]) -> Option<i32> {
    let t = trim(token);
    let digits = t
        .strip_prefix(b"+")
        .or_else(|| t.strip_prefix(b"-"))
        .unwrap_or(t);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(t).ok()?.parse().ok()
}

fn token_string(token: Option<&&[u8]>) -> String {
    token
        .map(|t| String::from_utf8_lossy(trim(t)).into_owned())
        .unwrap_or_default()
}

fn line_command(mode: LineMode, args: &[u8]) -> PplbCommand {
    let params = split_params(args);
    let num = |i: usize| params.get(i).and_then(|t| number(t));
    PplbCommand::Line {
        mode,
        x: num(0),
        y: num(1),
        width: num(2),
        height: num(3),
    }
}

fn unsupported(name: &str) -> PplbCommand {
    PplbCommand::Unsupported {
        name: name.to_owned(),
    }
}

fn unknown() -> PplbCommand {
    PplbCommand::Unknown {
        reason: PplbUnknownReason::UnknownCommand,
    }
}

/// Parses a whole stream at once.
pub fn parse_pplb(bytes: &[u8]) -> Vec<PplbDecoded> {
    let mut parser = PplbParser::new();
    let mut out = parser.feed(bytes);
    out.extend(parser.finish());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands(input: &[u8]) -> Vec<PplbCommand> {
        parse_pplb(input).into_iter().map(|d| d.command).collect()
    }

    #[test]
    fn text_with_escapes_and_commas() {
        let out = commands(b"A10,20,0,3,1,2,R,\"a,\\\"b\\\\\"\r\n");
        assert_eq!(
            out,
            vec![PplbCommand::TextField {
                x: Some(10),
                y: Some(20),
                rotation: Some(0),
                font: "3".to_owned(),
                horizontal: Some(1),
                vertical: Some(2),
                reverse: true,
                text: Some("a,\"b\\".to_owned()),
                variables: false,
            }]
        );
    }

    #[test]
    fn variables_are_flagged() {
        let out = commands(b"A1,1,0,1,1,1,N,\"Lot \"V01\n");
        assert!(matches!(
            &out[0],
            PplbCommand::TextField { text: Some(t), variables: true, .. } if t == "Lot "
        ));
        let out = commands(b"A1,1,0,1,1,1,N,C0\n");
        assert!(matches!(
            &out[0],
            PplbCommand::TextField {
                text: None,
                variables: true,
                ..
            }
        ));
    }

    #[test]
    fn code_page_changes_decoding() {
        let out = commands(b"I8,1,001\nA0,0,0,1,1,1,N,\"\x87\"\nI8,0\nA0,0,0,1,1,1,N,\"\x87\"\n");
        assert!(matches!(&out[1], PplbCommand::TextField { text: Some(t), .. } if t == "ç"));
        assert!(matches!(&out[3], PplbCommand::TextField { text: Some(t), .. } if t == "ç"));
        let out = commands(b"I8,3\nA0,0,0,1,1,1,N,\"\x84\"\nI8,A\nA0,0,0,1,1,1,N,\"\xe7\"\n");
        assert!(matches!(&out[1], PplbCommand::TextField { text: Some(t), .. } if t == "ã"));
        assert!(matches!(&out[3], PplbCommand::TextField { text: Some(t), .. } if t == "ç"));
    }

    #[test]
    fn media_and_gap() {
        assert_eq!(
            commands(b"Q400,24\nQ80,0\nQ600,B16,-8\n"),
            vec![
                PplbCommand::FormLength {
                    length: Some(400),
                    gap: Some(24),
                    black_mark: None,
                    offset: None
                },
                PplbCommand::FormLength {
                    length: Some(80),
                    gap: Some(0),
                    black_mark: None,
                    offset: None
                },
                PplbCommand::FormLength {
                    length: Some(600),
                    gap: None,
                    black_mark: Some(16),
                    offset: Some(-8)
                },
            ]
        );
    }

    #[test]
    fn graphic_data_may_hold_line_feeds() {
        let mut input = b"GW0,0,2,2,".to_vec();
        input.extend_from_slice(&[LF, LF, b'P', LF]);
        input.extend_from_slice(b"\nP1\n");
        let out = parse_pplb(&input);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].bytes, b"GW0,0,2,2,\n\nP\n\n");
        assert_eq!(
            out[1].command,
            PplbCommand::Print {
                labels: Some(1),
                copies: None
            }
        );
    }

    #[test]
    fn a_line_without_its_feed_is_incomplete() {
        let out = commands(b"N\nP1");
        assert_eq!(
            out[1],
            PplbCommand::Unknown {
                reason: PplbUnknownReason::Incomplete
            }
        );
        let mut parser = PplbParser::new();
        assert_eq!(parser.feed(b"P1").len(), 0);
        assert_eq!(parser.feed(b"\r\n").len(), 1);
    }
}
