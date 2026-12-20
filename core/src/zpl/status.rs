//! The `~HS` (host status return) reply.
//!
//! From the Zebra ZPL programming guide (`~HS`): the printer answers with
//! three strings, each `STX ... ETX CR LF`:
//!
//! ```text
//! <STX>aaa,b,c,dddd,eee,f,g,h,iii,j,k,l<ETX><CR><LF>
//! <STX>mmm,n,o,p,q,r,s,t,uuuuuuuu,v,www<ETX><CR><LF>
//! <STX>xxxx,y<ETX><CR><LF>
//! ```
//!
//! The guide also says the printer **sends no response** while it is in
//! one of these conditions: media out, ribbon out, head open, rewinder full,
//! head over-temperature. PhantomPOS follows it: with "no labels"
//! (`paperOut`) or "head open" (`coverOpen`) active, `~HS` gets no reply, so
//! a host sees a timeout, as with a real printer. "Paused" (`offline`)
//! answers with the pause flag (string 1, field `c`). So the paper out flag
//! (`b`) and the head up flag (`o`) are always 0 in a reply.
//!
//! Fields the simulator does not model carry the values of an idle printer
//! that is ready:
//!
//! | Field | Value | Meaning |
//! | --- | --- | --- |
//! | `aaa` | `030` | 9600 baud, 8 data bits, 1 stop bit, no parity, Xon/Xoff |
//! | `dddd` | label length | the length the next label would have, in dots (`^LL` or the profile) |
//! | `eee` | `000` | no formats in the receive buffer (they are printed at once) |
//! | `f`, `g`, `j`, `k`, `l` | `0` | buffer not full, no diagnostics, RAM intact, temperature in range |
//! | `h` | `0` or `1` | 1 while this connection has a format open (`^XA` without `^XZ`) |
//! | `iii` | `000` | unused |
//! | `mmm` | `000` | die-cut media, direct thermal |
//! | `n`, `p`, `q` | `0` | unused, ribbon in, direct thermal |
//! | `r` | `2` | tear-off |
//! | `s` | `0` | print width mode |
//! | `t` | `0` | no label waiting |
//! | `uuuuuuuu` | `00000000` | no labels remaining in a batch |
//! | `v` | `1` | always 1 |
//! | `www` | `000` | no graphics stored |
//! | `xxxx` | `1234` | the default password |
//! | `y` | `0` | static RAM not installed |

use crate::status::{PrinterStatus, ReplyKind, StatusFlag, StatusReply};

/// Mnemonic of the request, for the log.
pub const HOST_STATUS_MNEMONIC: &str = "~HS";

const STX: u8 = 0x02;
const ETX: u8 = 0x03;

/// The reply to `~HS` in `status`, or `None` when the printer does not
/// answer (no labels or head open; see the module docs). `label_length` is
/// in dots; `partial_format` is whether a format is open.
pub fn host_status_reply(
    status: &PrinterStatus,
    label_length: u32,
    partial_format: bool,
) -> Option<StatusReply> {
    if status.paper_out || status.cover_open {
        return None;
    }
    let paused = status.offline;
    let length = label_length.min(9999);
    let string1 = format!(
        "030,0,{},{length:04},000,0,0,{},000,0,0,0",
        u8::from(paused),
        u8::from(partial_format)
    );
    let string2 = "000,0,0,0,0,2,0,0,00000000,1,000";
    let string3 = "1234,0";
    let mut bytes = Vec::with_capacity(64);
    for text in [string1.as_str(), string2, string3] {
        bytes.push(STX);
        bytes.extend_from_slice(text.as_bytes());
        bytes.extend_from_slice(&[ETX, b'\r', b'\n']);
    }
    let mut flags = vec![if paused {
        StatusFlag::Paused
    } else {
        StatusFlag::Online
    }];
    if partial_format {
        flags.push(StatusFlag::PartialFormat);
    }
    Some(StatusReply {
        kind: ReplyKind::RealTime,
        bytes,
        flags,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(reply: &StatusReply) -> String {
        String::from_utf8(reply.bytes.clone()).expect("ASCII")
    }

    #[test]
    fn ready_printer() {
        let reply = host_status_reply(&PrinterStatus::default(), 400, false).expect("reply");
        assert_eq!(
            text(&reply),
            "\x02030,0,0,0400,000,0,0,0,000,0,0,0\x03\r\n\
             \x02000,0,0,0,0,2,0,0,00000000,1,000\x03\r\n\
             \x021234,0\x03\r\n"
        );
        assert_eq!(reply.kind, ReplyKind::RealTime);
        assert_eq!(reply.flags, vec![StatusFlag::Online]);
    }

    #[test]
    fn paused_with_a_format_open() {
        let status = PrinterStatus {
            offline: true,
            ..PrinterStatus::default()
        };
        let reply = host_status_reply(&status, 1772, true).expect("reply");
        assert!(text(&reply).starts_with("\x02030,0,1,1772,000,0,0,1,000,0,0,0\x03\r\n"));
        assert_eq!(
            reply.flags,
            vec![StatusFlag::Paused, StatusFlag::PartialFormat]
        );
    }

    #[test]
    fn no_reply_without_labels_or_with_the_head_open() {
        for status in [
            PrinterStatus {
                paper_out: true,
                ..PrinterStatus::default()
            },
            PrinterStatus {
                cover_open: true,
                offline: true,
                ..PrinterStatus::default()
            },
        ] {
            assert_eq!(host_status_reply(&status, 400, false), None);
        }
    }

    #[test]
    fn length_has_four_digits() {
        let reply = host_status_reply(&PrinterStatus::default(), 32_000, false).expect("reply");
        assert!(text(&reply).starts_with("\x02030,0,0,9999,"));
    }
}
