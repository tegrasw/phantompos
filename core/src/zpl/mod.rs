//! ZPL (Zebra Programming Language) parser and label model.
//!
//! Stage 7 of the SPEC ("Etiquetas: ZPL e PPLB"). The source of truth is the
//! Zebra ZPL programming guide
//! (<https://docs.zebra.com/us/en/printers/software/zpl-pg.html>); deliberate
//! deviations are documented in each module.
//!
//! One [`ZplParser`] and one [`LabelBuilder`] per connection:
//!
//! ```
//! use phantompos_core::zpl::{LabelBuilder, LabelConfig, LabelElement, ZplParser};
//!
//! let mut parser = ZplParser::new();
//! let mut builder = LabelBuilder::new(LabelConfig::default());
//!
//! // For every socket read (`batch` also goes to the command log):
//! let batch = parser.feed(b"^XA^FO50,50^ADN,36,20^FDHello^FS^XZ");
//! let labels = builder.apply_all(&batch);
//! assert_eq!(labels.len(), 1);
//! assert!(matches!(&labels[0].elements[0], LabelElement::Text { text, .. } if text == "Hello"));
//!
//! // When the connection ends:
//! let tail = parser.finish();
//! builder.apply_all(&tail);
//! assert!(builder.finish().is_none()); // no format left open
//! ```

pub(crate) mod code128;
mod command;
mod encoding;
mod fonts;
pub(crate) mod label;
mod parser;
mod session;
mod status;

pub use command::{
    Code128Mode, Justification, LineColor, Orientation, ZplCommand, ZplDecoded, ZplUnknownReason,
};
pub use encoding::ZplEncoding;
pub use fonts::Dpi;
pub use label::{
    IncompleteFormat, Label, LabelBuilder, LabelConfig, LabelElement, LabelNote,
    MAX_BARCODE_HEIGHT, MAX_LABEL_LENGTH, NoteKind, ZplRender, render_zpl,
};
pub use parser::{MAX_PARAMS, ZplParser, parse_zpl};
pub use session::{ZplEvent, ZplOutput, ZplSession};
pub use status::{HOST_STATUS_MNEMONIC, host_status_reply};
