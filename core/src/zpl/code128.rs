//! `^BC` field data to Code 128 symbol values.
//!
//! Source: Zebra ZPL programming guide, `^BC` ("Code 128 Subsets" and
//! "Code 128 Invocation Characters").
//!
//! Mode N (no mode): the data may start with a start code (`>9` subset A,
//! `>:` B, `>;` C); without one, subset B is used. Invocation codes inside
//! the data: `><` 62, `>0` 30 (`>`), `>=` 94 (`~` in B), `>1` 95, `>2` FNC3,
//! `>3` FNC2, `>4` SHIFT, `>5` CODE C, `>6` CODE B (A, C) or FNC4 (B), `>7`
//! FNC4 (A) or CODE A (B, C), `>8` FNC1. In subset C the data is digit
//! pairs: a non-digit as the first character of a pair is ignored, a
//! non-digit as the second invalidates the pair, and an unpaired digit
//! before a code change (or at the end) is ignored.
//!
//! Mode A (automatic): the printer picks the subsets; "a string of four or
//! more numeric digits causes an automatic shift to Subset C". `>8` is
//! still FNC1, `>0`, `>=` and `><` still stand for `>`, `~` and `^`, and
//! start codes are ignored. Deliberate choices where the guide is silent:
//! an odd run of digits keeps its first digit in the current subset; data
//! starts in C only when it begins with four or more digits; control
//! characters use subset A.
//!
//! Deliberate deviation: the guide describes subset A as "programmed in
//! pairs of digits"; here subset A takes characters, like the Code 128
//! standard (`>9ABC` encodes `ABC`). Modes U and D and the UCC check digit
//! are not drawn.

use super::command::Code128Mode;

const SHIFT_TO_C: u8 = 99;
const SHIFT_TO_B: u8 = 100;
const SHIFT_TO_A: u8 = 101;
const FNC1: u8 = 102;
const START_A: u8 = 103;
const START_B: u8 = 104;
const START_C: u8 = 105;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Subset {
    A,
    B,
    C,
}

/// Symbol values (start code first, no check character) and the
/// interpretation line text, or `None` when nothing can be encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Values {
    pub values: Vec<u8>,
    pub text: String,
}

pub(crate) fn encode(data: &[u8], mode: Code128Mode) -> Option<Values> {
    let values = match mode {
        Code128Mode::None => manual(data),
        Code128Mode::Automatic => automatic(data),
        Code128Mode::Ucc | Code128Mode::UccEan => return None,
    }?;
    // A start code alone is not a barcode.
    (values.values.len() > 1).then_some(values)
}

fn ab_value(subset: Subset, c: u8) -> Option<u8> {
    match (subset, c) {
        (Subset::A, 0x00..=0x1F) => Some(c.wrapping_add(64)),
        (Subset::A, 0x20..=0x5F) | (Subset::B, 0x20..=0x7F) => Some(c.wrapping_sub(0x20)),
        _ => None,
    }
}

fn printable(c: u8) -> Option<char> {
    (0x20..0x7F).contains(&c).then(|| char::from(c))
}

fn manual(data: &[u8]) -> Option<Values> {
    let (mut subset, start, mut rest) = match data {
        [b'>', b'9', rest @ ..] => (Subset::A, START_A, rest),
        [b'>', b':', rest @ ..] => (Subset::B, START_B, rest),
        [b'>', b';', rest @ ..] => (Subset::C, START_C, rest),
        _ => (Subset::B, START_B, data),
    };
    let mut values = vec![start];
    let mut text = String::new();
    // A pending digit of subset C waiting for its pair.
    let mut half: Option<u8> = None;
    while let Some((&c, tail)) = rest.split_first() {
        rest = tail;
        if c == b'>' {
            let Some((&code, tail)) = rest.split_first() else {
                break;
            };
            rest = tail;
            half = None;
            let value = match (code, subset) {
                (b'<', _) => 62,
                (b'0', _) => 30,
                (b'=', _) => 94,
                (b'1', _) => 95,
                (b'2', _) => 96,
                (b'3', _) => 97,
                (b'4', _) => 98,
                (b'5', Subset::A | Subset::B) => {
                    subset = Subset::C;
                    SHIFT_TO_C
                }
                (b'6', Subset::A | Subset::C) => {
                    subset = Subset::B;
                    SHIFT_TO_B
                }
                (b'6', Subset::B) => 100,
                (b'7', Subset::B | Subset::C) => {
                    subset = Subset::A;
                    SHIFT_TO_A
                }
                (b'7', Subset::A) => 101,
                (b'8', _) => FNC1,
                // A start code or an unknown code inside the data.
                _ => continue,
            };
            values.push(value);
            if subset != Subset::C
                && let (b'0' | b'=' | b'<', Some(ch)) = (code, value_char(value))
            {
                text.push(ch);
            }
            continue;
        }
        match subset {
            Subset::C => match (half, c.is_ascii_digit()) {
                (None, true) => half = Some(c),
                (None, false) => {}
                (Some(first), true) => {
                    values.push(pair(first, c));
                    text.push(char::from(first));
                    text.push(char::from(c));
                    half = None;
                }
                (Some(_), false) => half = None,
            },
            Subset::A | Subset::B => {
                if let Some(v) = ab_value(subset, c) {
                    values.push(v);
                    if let Some(ch) = printable(c) {
                        text.push(ch);
                    }
                }
            }
        }
    }
    Some(Values { values, text })
}

/// Value of a subset C digit pair.
fn pair(tens: u8, ones: u8) -> u8 {
    tens.wrapping_sub(b'0')
        .wrapping_mul(10)
        .wrapping_add(ones.wrapping_sub(b'0'))
}

/// The character a value stands for in subset B (for `>0`, `>=`, `><`).
fn value_char(value: u8) -> Option<char> {
    printable(value.wrapping_add(0x20))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    Char(u8),
    Fnc1,
}

fn tokens(data: &[u8]) -> Vec<Token> {
    let mut out = Vec::with_capacity(data.len());
    let mut rest = data;
    while let Some((&c, tail)) = rest.split_first() {
        rest = tail;
        if c != b'>' {
            out.push(Token::Char(c));
            continue;
        }
        let Some((&code, tail)) = rest.split_first() else {
            break;
        };
        rest = tail;
        match code {
            b'0' => out.push(Token::Char(b'>')),
            b'=' => out.push(Token::Char(b'~')),
            b'<' => out.push(Token::Char(b'^')),
            b'8' => out.push(Token::Fnc1),
            _ => {}
        }
    }
    out
}

fn digit_run(tokens: &[Token]) -> usize {
    tokens
        .iter()
        .take_while(|t| matches!(t, Token::Char(c) if c.is_ascii_digit()))
        .count()
}

/// The subset a plain encoding starts in (PPLB `B` types `1A`, `1B`, `1C`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlainSubset {
    A,
    B,
    C,
}

/// Encodes data with no invocation codes: every byte is a character (PPLB
/// `B`). `None` picks the subsets automatically, as ZPL mode A does;
/// `Some` keeps one subset for the whole symbol. Returns `None` when a
/// character does not exist in the subset (or subset C gets a non-digit or
/// an odd number of digits) or the data is empty.
pub(crate) fn encode_plain(data: &[u8], subset: Option<PlainSubset>) -> Option<Values> {
    let values = match subset {
        None => automatic_tokens(data.iter().copied().map(Token::Char).collect()),
        Some(PlainSubset::C) => {
            let (pairs, odd) = data.as_chunks::<2>();
            if !odd.is_empty() || !data.iter().all(u8::is_ascii_digit) {
                return None;
            }
            let mut values = vec![START_C];
            values.extend(pairs.iter().map(|[a, b]| pair(*a, *b)));
            let text = data.iter().map(|&c| char::from(c)).collect();
            Some(Values { values, text })
        }
        Some(s) => {
            let (subset, start) = if s == PlainSubset::A {
                (Subset::A, START_A)
            } else {
                (Subset::B, START_B)
            };
            let mut values = vec![start];
            let mut text = String::new();
            for &c in data {
                values.push(ab_value(subset, c)?);
                if let Some(ch) = printable(c) {
                    text.push(ch);
                }
            }
            Some(Values { values, text })
        }
    }?;
    (values.values.len() > 1).then_some(values)
}

fn automatic(data: &[u8]) -> Option<Values> {
    automatic_tokens(tokens(data))
}

fn automatic_tokens(tokens: Vec<Token>) -> Option<Values> {
    let mut values = Vec::new();
    let mut text = String::new();
    let mut subset = if digit_run(&tokens) >= 4 {
        values.push(START_C);
        Subset::C
    } else if matches!(tokens.first(), Some(Token::Char(c)) if *c < 0x20) {
        values.push(START_A);
        Subset::A
    } else {
        values.push(START_B);
        Subset::B
    };
    let mut i = 0_usize;
    while let Some(&token) = tokens.get(i) {
        let rest = tokens.get(i..).unwrap_or(&[]);
        let run = digit_run(rest);
        if subset == Subset::C {
            if run >= 2 {
                let (Some(Token::Char(a)), Some(Token::Char(b))) = (rest.first(), rest.get(1))
                else {
                    break;
                };
                values.push(pair(*a, *b));
                text.push(char::from(*a));
                text.push(char::from(*b));
                i = i.saturating_add(2);
                continue;
            }
            if token == Token::Fnc1 {
                values.push(FNC1);
                i = i.saturating_add(1);
                continue;
            }
            let next = match token {
                Token::Char(c) if c < 0x20 => Subset::A,
                _ => Subset::B,
            };
            values.push(if next == Subset::A {
                SHIFT_TO_A
            } else {
                SHIFT_TO_B
            });
            subset = next;
            continue;
        }
        if run >= 4 {
            if run % 2 == 1 {
                // Odd run: its first digit stays in the current subset.
                if let Token::Char(c) = token {
                    values.push(ab_value(subset, c)?);
                    text.push(char::from(c));
                }
                i = i.saturating_add(1);
            }
            values.push(SHIFT_TO_C);
            subset = Subset::C;
            continue;
        }
        match token {
            Token::Fnc1 => values.push(FNC1),
            Token::Char(c) => {
                let needed = if c < 0x20 {
                    Subset::A
                } else if c >= 0x60 {
                    Subset::B
                } else {
                    subset
                };
                if needed != subset {
                    values.push(if needed == Subset::A {
                        SHIFT_TO_A
                    } else {
                        SHIFT_TO_B
                    });
                    subset = needed;
                }
                values.push(ab_value(subset, c)?);
                if let Some(ch) = printable(c) {
                    text.push(ch);
                }
            }
        }
        i = i.saturating_add(1);
    }
    Some(Values { values, text })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(data: &[u8], mode: Code128Mode) -> Vec<u8> {
        encode(data, mode).unwrap().values
    }

    #[test]
    fn default_subset_b() {
        // T E S T E - 0 0 0 1 in subset B: value = ASCII - 32.
        assert_eq!(
            values(b"TESTE-0001", Code128Mode::None),
            vec![104, 52, 37, 51, 52, 37, 13, 16, 16, 16, 17]
        );
        assert_eq!(values(b">:abc", Code128Mode::None), vec![104, 65, 66, 67]);
    }

    #[test]
    fn subset_c_pairs_and_changes() {
        assert_eq!(
            values(b">;123456>6AB", Code128Mode::None),
            vec![105, 12, 34, 56, 100, 33, 34]
        );
        // A non-digit as the first character of a pair is ignored.
        assert_eq!(values(b">;12D34", Code128Mode::None), vec![105, 12, 34]);
        assert_eq!(
            values(b">;>8010012345678", Code128Mode::None),
            vec![105, 102, 1, 0, 12, 34, 56, 78]
        );
    }

    #[test]
    fn escapes_in_b() {
        let v = encode(b"A>0B>=C", Code128Mode::None).unwrap();
        assert_eq!(v.values, vec![104, 33, 30, 34, 94, 35]);
        assert_eq!(v.text, "A>B~C");
    }

    #[test]
    fn automatic_mode() {
        assert_eq!(
            values(b"12345678ABC", Code128Mode::Automatic),
            vec![105, 12, 34, 56, 78, 100, 33, 34, 35]
        );
        assert_eq!(
            values(b"AB1234567CD", Code128Mode::Automatic),
            vec![104, 33, 34, 17, 99, 23, 45, 67, 100, 35, 36]
        );
        assert_eq!(
            values(b"123", Code128Mode::Automatic),
            vec![104, 17, 18, 19]
        );
    }

    #[test]
    fn plain_encoding() {
        let plain = |data: &[u8], s| encode_plain(data, s).map(|v| v.values);
        // `>` is a character, not an invocation code.
        assert_eq!(
            plain(b"A>0", Some(PlainSubset::B)),
            Some(vec![104, 33, 30, 16])
        );
        assert_eq!(
            plain(b"1234", Some(PlainSubset::C)),
            Some(vec![105, 12, 34])
        );
        assert_eq!(plain(b"123", Some(PlainSubset::C)), None);
        assert_eq!(plain(b"ab", Some(PlainSubset::A)), None);
        assert_eq!(
            plain(b"12345678ABC", None),
            Some(vec![105, 12, 34, 56, 78, 100, 33, 34, 35])
        );
        assert_eq!(plain(b"", None), None);
    }

    #[test]
    fn nothing_to_encode() {
        assert_eq!(encode(b"", Code128Mode::None), None);
        assert_eq!(encode(b">;", Code128Mode::None), None);
        assert_eq!(encode(b"123", Code128Mode::Ucc), None);
    }
}
