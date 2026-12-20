//! PPLB (Argox Printer Programming Language B) parser and labels.
//!
//! Stage 10 of the SPEC ("Etiquetas: ZPL e PPLB"). Sources, in order:
//! Argox's PPLB documentation (only overviews could be read: five fonts,
//! code pages, "compatible with the language on the Eltron's printers"),
//! Elgin's "BPLB Manual de programação" rev. 3.0 for the Elgin L42 (the
//! command list and parameters) and, where both are silent, Zebra's EPL
//! Programming Guide 14245L-003 (font cells, escapes in data, Code 128
//! types). Deliberate deviations are documented in each module.
//!
//! Labels use the ZPL model ([`crate::zpl::Label`]) so the UI draws and
//! exports both languages the same way.
//!
//! ```
//! use phantompos_core::pplb::{PplbEvent, PplbSession};
//! use phantompos_core::zpl::{LabelConfig, LabelElement};
//! use phantompos_core::PrinterStatus;
//!
//! let mut session = PplbSession::new(LabelConfig::default(), PrinterStatus::default());
//! let out = session.feed(b"N\nA50,50,0,3,1,1,N,\"Hello\"\nP1\n", PrinterStatus::default());
//! let PplbEvent::LabelCompleted { label, .. } = &out.events[0];
//! assert!(matches!(&label.elements[0], LabelElement::Text { text, .. } if text == "Hello"));
//! ```

mod command;
mod fonts;
mod label;
mod parser;
mod session;

pub use command::{LineMode, Media, PplbCommand, PplbDecoded, PplbUnknownReason};
pub use label::{LabelBuilder, render_pplb};
pub use parser::{MAX_GRAPHIC, MAX_LINE, PplbParser, parse_pplb};
pub use session::{PplbEvent, PplbOutput, PplbSession};
