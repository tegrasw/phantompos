//! `^CI` character encodings and `^FH` hexadecimal escapes.
//!
//! Source: Zebra ZPL programming guide, `^CI`, `^FD`, `^FH` and "Zebra Code
//! Page 850". Supported sets:
//!
//! * `^CI0` (U.S.A. 1, the power-up value): the guide says values 0-12 are
//!   Zebra Code Page 850 with national replacements; U.S.A. 1 has none, but
//!   on the resident fonts hex 5C prints a cent sign ("Zebra Code Page
//!   850"), and `^FD` says `^CI13` is needed to print a backslash.
//! * `^CI13`: Zebra Code Page 850, with the backslash at 5C.
//! * `^CI27`: Zebra Code Page 1252.
//! * `^CI28`: UTF-8 (firmware x.14 and later). Invalid sequences decode as
//!   U+FFFD.
//!
//! The upper halves come from the IBM CP850 and Windows-1252 tables already
//! used for ESC/POS; the guide shows the Zebra pages only as images.
//! Deliberate deviation: the other sets (1-12, 14-26, 29-36) are logged with
//! `encoding: null` and the previous set stays in effect.

use serde::{Deserialize, Serialize};

use crate::codepage::CodePage;

/// A supported `^CI` encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ZplEncoding {
    /// `^CI0`: U.S.A. 1 (Zebra Code Page 850, cent sign at 5C).
    #[default]
    Usa1,
    /// `^CI13`: Zebra Code Page 850.
    Cp850,
    /// `^CI27`: Zebra Code Page 1252.
    Cp1252,
    /// `^CI28`: Unicode, UTF-8.
    Utf8,
}

impl ZplEncoding {
    /// The encoding selected by `^CI a`, if this version implements it.
    pub fn from_ci(value: u32) -> Option<Self> {
        match value {
            0 => Some(Self::Usa1),
            13 => Some(Self::Cp850),
            27 => Some(Self::Cp1252),
            28 => Some(Self::Utf8),
            _ => None,
        }
    }

    /// Decodes field data bytes. Control bytes (below 0x20) print nothing on
    /// a Zebra printer and are dropped.
    pub fn decode(self, bytes: &[u8]) -> String {
        match self {
            Self::Utf8 => String::from_utf8_lossy(bytes)
                .chars()
                .filter(|c| !c.is_control())
                .collect(),
            Self::Usa1 | Self::Cp850 | Self::Cp1252 => bytes
                .iter()
                .filter(|&&b| b >= 0x20)
                .map(|&b| self.decode_byte(b))
                .collect(),
        }
    }

    fn decode_byte(self, b: u8) -> char {
        match (self, b) {
            (Self::Usa1, 0x5C) => '¢',
            (_, 0x20..=0x7E) => char::from(b),
            (Self::Cp1252, _) => CodePage::Windows1252.decode_byte(b),
            _ => CodePage::Cp850.decode_byte(b),
        }
    }
}

/// Replaces `^FH` escapes (`indicator` followed by two hexadecimal digits)
/// with the byte they name. An indicator not followed by two hexadecimal
/// digits is kept as an ordinary character (the guide requires two).
pub(crate) fn unescape_hex(data: &[u8], indicator: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0_usize;
    while let Some(&b) = data.get(i) {
        if b == indicator {
            let hi = data.get(i.saturating_add(1)).and_then(|&c| hex_value(c));
            let lo = data.get(i.saturating_add(2)).and_then(|&c| hex_value(c));
            if let (Some(hi), Some(lo)) = (hi, lo) {
                out.push((hi << 4) | lo);
                i = i.saturating_add(3);
                continue;
            }
        }
        out.push(b);
        i = i.saturating_add(1);
    }
    out
}

fn hex_value(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c.wrapping_sub(b'0')),
        b'a'..=b'f' => Some(c.wrapping_sub(b'a').wrapping_add(10)),
        b'A'..=b'F' => Some(c.wrapping_sub(b'A').wrapping_add(10)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_pages() {
        assert_eq!(ZplEncoding::Cp850.decode(&[0x87, 0xC6, 0x5C]), "çã\\");
        assert_eq!(ZplEncoding::Usa1.decode(&[0x5C, 0x87]), "¢ç");
        assert_eq!(ZplEncoding::Cp1252.decode(&[0x80, 0xE7]), "€ç");
        assert_eq!(ZplEncoding::Utf8.decode("Ação".as_bytes()), "Ação");
        assert_eq!(ZplEncoding::Utf8.decode(&[0x41, 0xC3, 0x28]), "A\u{FFFD}(");
        assert_eq!(ZplEncoding::Cp850.decode(b"a\r\nb"), "ab");
    }

    #[test]
    fn hex_escapes() {
        assert_eq!(unescape_hex(b"a_5Eb_7e", b'_'), b"a^b~");
        assert_eq!(unescape_hex(b"_G1 _4", b'_'), b"_G1 _4");
        assert_eq!(unescape_hex(b"\\41", b'\\'), b"A");
    }

    #[test]
    fn json_names() {
        assert_eq!(
            serde_json::to_string(&ZplEncoding::Utf8).unwrap(),
            "\"utf8\""
        );
        assert_eq!(
            serde_json::to_string(&ZplEncoding::Usa1).unwrap(),
            "\"usa1\""
        );
    }
}
