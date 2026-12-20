//! One PPLB connection: parser + label builder.
//!
//! The PPLB counterpart of [`crate::zpl::ZplSession`]: the backend feeds it
//! each socket read with the current simulated [`PrinterStatus`] and gets
//! the decoded commands (for the log) and, in stream order, the labels
//! printed by `P`.
//!
//! **Error states**, as for ZPL: while "no labels" (`paperOut`), "head
//! open" (`coverOpen`) or "paused" (`offline`) is active, received commands
//! are decoded and logged but not applied. Whether a command is discarded
//! depends on the state when its last byte (its line feed) arrived, so with
//! a fixed state the result never depends on how the stream was split. The
//! parser still follows `I` in discarded commands. PPLB has no status query
//! in the SPEC: the states only stop printing.
//!
//! **Label byte ranges.** [`PplbEvent::LabelCompleted`] carries the stream
//! offset just after the `P` line: a label owns the bytes from the end of
//! the previous label (or the stream start) to that offset. With the usual
//! `N` ... `P` per label, each range is a PPLB file that prints that label;
//! state kept from earlier labels (`q`, `Q`, `R`, `I`, and the image buffer
//! when no `N` clears it) is not part of the range.

use std::collections::VecDeque;

use super::command::PplbDecoded;
use super::label::LabelBuilder;
use super::parser::PplbParser;
use crate::session::Suppressed;
use crate::status::{PrinterStatus, SuppressReason};
use crate::zpl::{Label, LabelConfig};

/// Something a batch did besides being logged, in stream order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PplbEvent {
    /// `P` printed a label.
    LabelCompleted {
        label: Label,
        /// Stream offset just after the `P` line (exclusive).
        end: u64,
    },
}

/// What one [`PplbSession::feed`] (or [`PplbSession::finish`]) produced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PplbOutput {
    /// Every command decoded in this batch, discarded ones included.
    pub commands: Vec<PplbDecoded>,
    pub events: Vec<PplbEvent>,
    /// `Some` when commands of this batch were discarded.
    pub suppressed: Option<Suppressed>,
}

/// Parser, label builder and status of one PPLB connection.
#[derive(Debug, Clone)]
pub struct PplbSession {
    parser: PplbParser,
    builder: LabelBuilder,
    status: PrinterStatus,
    /// Stream ranges not yet decoded and the error state they were received
    /// in: `(end offset, exclusive; reason)`, in stream order.
    segments: VecDeque<(u64, Option<SuppressReason>)>,
}

impl PplbSession {
    pub fn new(config: LabelConfig, status: PrinterStatus) -> Self {
        Self {
            parser: PplbParser::new(),
            builder: LabelBuilder::new(config),
            status,
            segments: VecDeque::new(),
        }
    }

    /// Profile for labels printed from now on (`q` and `Q` still win).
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
    pub fn feed(&mut self, bytes: &[u8], status: PrinterStatus) -> PplbOutput {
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
        let mut output = PplbOutput::default();
        self.process(&commands, &mut output);
        output.commands = commands;
        self.prune();
        output
    }

    /// Ends the stream: flushes the parser. An image never printed is
    /// dropped, as on a printer that never gets its `P`.
    pub fn finish(&mut self, status: PrinterStatus) -> PplbOutput {
        self.status = status;
        let commands = self.parser.finish();
        let mut output = PplbOutput::default();
        self.process(&commands, &mut output);
        output.commands = commands;
        self.segments.clear();
        output
    }

    fn process(&mut self, commands: &[PplbDecoded], output: &mut PplbOutput) {
        for decoded in commands {
            let len = u64::try_from(decoded.bytes.len()).unwrap_or(u64::MAX);
            let end = decoded.offset.saturating_add(len);
            if let Some(reason) = self.reason_at(end.saturating_sub(1)) {
                if len > 0 {
                    let bytes = output.suppressed.map_or(0, |s| s.bytes).saturating_add(len);
                    output.suppressed = Some(Suppressed { reason, bytes });
                }
                continue;
            }
            if let Some(label) = self.builder.apply(&decoded.command) {
                output.events.push(PplbEvent::LabelCompleted { label, end });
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

    const LABEL: &[u8] = b"N\nA10,10,0,3,1,1,N,\"ok\"\nP1\n";

    fn ends(output: &PplbOutput) -> Vec<u64> {
        output
            .events
            .iter()
            .map(|PplbEvent::LabelCompleted { end, .. }| *end)
            .collect()
    }

    #[test]
    fn labels_carry_their_end_offset() {
        let mut session = PplbSession::new(LabelConfig::default(), PrinterStatus::default());
        let mut input = LABEL.to_vec();
        input.extend_from_slice(LABEL);
        let output = session.feed(&input, PrinterStatus::default());
        let len = LABEL.len() as u64;
        assert_eq!(ends(&output), vec![len, 2 * len]);
    }

    #[test]
    fn error_states_print_nothing() {
        let mut session = PplbSession::new(LabelConfig::default(), PrinterStatus::default());
        let paused = PrinterStatus {
            offline: true,
            ..PrinterStatus::default()
        };
        let output = session.feed(LABEL, paused);
        assert!(output.events.is_empty());
        let suppressed = output.suppressed.expect("suppressed");
        assert_eq!(suppressed.reason, SuppressReason::Offline);
        assert_eq!(suppressed.bytes, LABEL.len() as u64);
        assert_eq!(output.commands.len(), 3);
    }

    #[test]
    fn the_buffer_is_kept_after_print() {
        let mut session = PplbSession::new(LabelConfig::default(), PrinterStatus::default());
        let output = session.feed(
            b"N\nX0,0,2,10,10\nP1\nP2,3\nN\nP1\n",
            PrinterStatus::default(),
        );
        let labels: Vec<(usize, u32)> = output
            .events
            .iter()
            .map(|PplbEvent::LabelCompleted { label, .. }| (label.elements.len(), label.copies))
            .collect();
        assert_eq!(labels, vec![(1, 1), (1, 6), (0, 1)]);
    }
}
