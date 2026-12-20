//! One ZPL connection: parser + label builder + `~HS` replies.
//!
//! The ZPL counterpart of [`crate::Session`]: the backend feeds it each
//! socket read with the current simulated [`PrinterStatus`] and gets the
//! decoded commands (for the log) and, in stream order, the labels printed
//! by `^XZ` and the replies to write back.
//!
//! **Error states**, as for ESC/POS: while "no labels" (`paperOut`), "head
//! open" (`coverOpen`) or "paused" (`offline`) is active, received commands
//! are decoded and logged but not applied, except `~HS`. Whether a command
//! is discarded depends on the state when its last byte arrived, so with a
//! fixed state the result never depends on how the stream is split. A
//! format open before the error continues after recovery (the commands
//! received meanwhile are missing from it). Deliberate deviation, as for
//! receipts: a real printer keeps the data and prints it after recovery.
//! The parser still follows `^CI` and `^FH` in discarded commands, so later
//! field data is decoded as the host meant it.
//!
//! `~HS` is answered at once in every state where the guide says the
//! printer answers (see [`super::status`]). There is no Automatic Status
//! Back in ZPL.
//!
//! **Label byte ranges.** [`ZplEvent::LabelCompleted`] carries the stream
//! offset just after the `^XZ`: a label owns the bytes from the end of the
//! previous label (or the stream start) to that offset, so each range is a
//! ZPL file that prints that label (state kept from earlier formats, such as
//! `^PW`, `^LL`, `^LH`, `^CF` and `^CI`, is not part of the range).

use std::collections::VecDeque;

use super::command::{ZplCommand, ZplDecoded};
use super::label::{IncompleteFormat, Label, LabelBuilder, LabelConfig};
use super::parser::ZplParser;
use super::status::{HOST_STATUS_MNEMONIC, host_status_reply};
use crate::session::{Reply, Suppressed};
use crate::status::{PrinterStatus, SuppressReason};

/// Something a batch did besides being logged, in stream order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZplEvent {
    /// `^XZ` printed a label.
    LabelCompleted {
        label: Label,
        /// Stream offset just after the `^XZ` (exclusive).
        end: u64,
    },
    /// Bytes to send to the host.
    Reply(Reply),
    /// From [`ZplSession::finish`]: the stream ended with a format open,
    /// which is not printed.
    FormatIncomplete(IncompleteFormat),
}

/// What one [`ZplSession::feed`] (or [`ZplSession::finish`]) produced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZplOutput {
    /// Every command decoded in this batch, discarded ones included.
    pub commands: Vec<ZplDecoded>,
    pub events: Vec<ZplEvent>,
    /// `Some` when commands of this batch were discarded.
    pub suppressed: Option<Suppressed>,
}

/// Parser, label builder and status of one ZPL connection.
#[derive(Debug, Clone)]
pub struct ZplSession {
    parser: ZplParser,
    builder: LabelBuilder,
    status: PrinterStatus,
    /// Stream ranges not yet decoded and the error state they were received
    /// in: `(end offset, exclusive; reason)`, in stream order.
    segments: VecDeque<(u64, Option<SuppressReason>)>,
}

impl ZplSession {
    pub fn new(config: LabelConfig, status: PrinterStatus) -> Self {
        Self {
            parser: ZplParser::new(),
            builder: LabelBuilder::new(config),
            status,
            segments: VecDeque::new(),
        }
    }

    /// Profile for labels printed from now on (`^PW` and `^LL` still win).
    pub fn set_config(&mut self, config: LabelConfig) {
        self.builder.set_config(config);
    }

    pub fn config(&self) -> LabelConfig {
        self.builder.config()
    }

    /// The state this session last saw.
    pub fn status(&self) -> PrinterStatus {
        self.status
    }

    /// Parses one socket read received in `status`.
    pub fn feed(&mut self, bytes: &[u8], status: PrinterStatus) -> ZplOutput {
        self.status = status;
        if !bytes.is_empty() {
            let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
            let end = self.parser.bytes_consumed().saturating_add(len);
            let reason = status.suppress_reason();
            match self.segments.back_mut() {
                Some(last) if last.1 == reason => last.0 = end,
                _ => self.segments.push_back((end, reason)),
            }
        }
        let commands = self.parser.feed(bytes);
        let mut output = ZplOutput::default();
        self.process(&commands, &mut output);
        output.commands = commands;
        self.prune();
        output
    }

    /// Ends the stream: flushes the parser; a format still open is reported
    /// as [`ZplEvent::FormatIncomplete`] and not printed.
    pub fn finish(&mut self, status: PrinterStatus) -> ZplOutput {
        self.status = status;
        let commands = self.parser.finish();
        let mut output = ZplOutput::default();
        self.process(&commands, &mut output);
        output.commands = commands;
        self.segments.clear();
        if let Some(incomplete) = self.builder.finish() {
            output.events.push(ZplEvent::FormatIncomplete(incomplete));
        }
        output
    }

    fn process(&mut self, commands: &[ZplDecoded], output: &mut ZplOutput) {
        for decoded in commands {
            let len = u64::try_from(decoded.bytes.len()).unwrap_or(u64::MAX);
            let end = decoded.offset.saturating_add(len);
            if let ZplCommand::HostStatus = decoded.command {
                let reply = host_status_reply(
                    &self.status,
                    self.builder.label_length(),
                    self.builder.is_open(),
                );
                if let Some(reply) = reply {
                    output.events.push(ZplEvent::Reply(Reply {
                        request: HOST_STATUS_MNEMONIC.to_owned(),
                        reply,
                    }));
                }
                continue;
            }
            if let Some(reason) = self.reason_at(end.saturating_sub(1)) {
                if len > 0 {
                    let bytes = output.suppressed.map_or(0, |s| s.bytes).saturating_add(len);
                    output.suppressed = Some(Suppressed { reason, bytes });
                }
                continue;
            }
            if let Some(label) = self.builder.apply(&decoded.command) {
                output.events.push(ZplEvent::LabelCompleted { label, end });
            }
        }
    }

    /// Error state in which the byte at `offset` was received.
    fn reason_at(&self, offset: u64) -> Option<SuppressReason> {
        self.segments
            .iter()
            .find(|(end, _)| *end > offset)
            .map_or_else(|| self.status.suppress_reason(), |(_, reason)| *reason)
    }

    /// Forgets the segments every future command starts after.
    fn prune(&mut self) {
        let pending = u64::try_from(self.parser.pending_bytes()).unwrap_or(u64::MAX);
        let first_pending = self.parser.bytes_consumed().saturating_sub(pending);
        while self
            .segments
            .front()
            .is_some_and(|(end, _)| *end <= first_pending)
        {
            self.segments.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LABEL: &[u8] = b"^XA^FO10,10^ADN^FDok^FS^XZ";

    fn paused() -> PrinterStatus {
        PrinterStatus {
            offline: true,
            ..PrinterStatus::default()
        }
    }

    fn labels(output: &ZplOutput) -> Vec<(usize, u64)> {
        output
            .events
            .iter()
            .filter_map(|e| match e {
                ZplEvent::LabelCompleted { label, end } => Some((label.elements.len(), *end)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn labels_carry_their_end_offset() {
        let mut session = ZplSession::new(LabelConfig::default(), PrinterStatus::default());
        let mut input = LABEL.to_vec();
        input.extend_from_slice(b"\r\n");
        input.extend_from_slice(LABEL);
        let output = session.feed(&input, PrinterStatus::default());
        let len = LABEL.len() as u64;
        assert_eq!(labels(&output), vec![(1, len), (1, 2 * len + 2)]);
        assert_eq!(output.suppressed, None);
    }

    #[test]
    fn error_states_discard_everything_but_host_status() {
        let mut session = ZplSession::new(LabelConfig::default(), PrinterStatus::default());
        let mut input = LABEL.to_vec();
        input.extend_from_slice(b"~HS");
        let output = session.feed(&input, paused());
        assert!(labels(&output).is_empty());
        let suppressed = output.suppressed.expect("suppressed");
        assert_eq!(suppressed.reason, SuppressReason::Offline);
        assert_eq!(suppressed.bytes, LABEL.len() as u64);
        let replies: Vec<_> = output
            .events
            .iter()
            .filter_map(|e| match e {
                ZplEvent::Reply(r) => Some(r.request.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(replies, vec!["~HS"]);

        // Head open: no reply at all.
        let head_open = PrinterStatus {
            cover_open: true,
            ..PrinterStatus::default()
        };
        let output = session.feed(b"~HS", head_open);
        assert!(output.events.is_empty());
        assert_eq!(output.commands.len(), 1);
    }

    #[test]
    fn the_state_of_the_last_byte_decides() {
        // `^FD` started while paused, ended (by `^FS`) after recovery.
        let mut session = ZplSession::new(LabelConfig::default(), PrinterStatus::default());
        session.feed(b"^XA^FO10,10^ADN^FDpart", PrinterStatus::default());
        let paused_out = session.feed(b"ly paused", paused());
        assert!(paused_out.suppressed.is_none());
        let output = session.feed(b"^FS^XZ", PrinterStatus::default());
        // The `^FD` item ended with a byte received while paused.
        assert_eq!(labels(&output), vec![(0, 37)]);
        assert_eq!(output.suppressed.map(|s| s.bytes), Some(16));
    }

    #[test]
    fn host_status_reports_the_open_format_and_length() {
        let mut session = ZplSession::new(LabelConfig::default(), PrinterStatus::default());
        let output = session.feed(b"^XA^LL240~HS", PrinterStatus::default());
        let Some(ZplEvent::Reply(reply)) = output.events.first() else {
            panic!("no reply: {output:?}");
        };
        let text = String::from_utf8(reply.reply.bytes.clone()).expect("ASCII");
        assert!(text.starts_with("\x02030,0,0,0240,000,0,0,1,"), "{text:?}");
    }

    #[test]
    fn finish_reports_an_open_format() {
        let mut session = ZplSession::new(LabelConfig::default(), PrinterStatus::default());
        session.feed(b"^XA^FO1,1^ADN^FDx^FS", PrinterStatus::default());
        let output = session.finish(PrinterStatus::default());
        assert_eq!(
            output.events,
            vec![ZplEvent::FormatIncomplete(IncompleteFormat { elements: 1 })]
        );
    }
}
