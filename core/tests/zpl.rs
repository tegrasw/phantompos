//! ZPL golden fixtures, fragmentation and robustness.
//!
//! Every `tests/fixtures/zpl/<name>.zpl` must match `<name>.json`:
//! `{ "dpi", "commands", "labels" }`, plus `"status"` (when not the normal
//! state), `"incomplete"` (a format left open), `"replies"` and
//! `"suppressed"` when they are not empty. Every stream runs through a
//! `ZplSession`. A `300dpi` tag in the name (`name.300dpi.zpl`) renders at
//! 300 dpi, anything else at 203 dpi; a tag of `paperOut`, `coverOpen`
//! and/or `offline` joined by `+` runs the stream in that state. The label
//! profile is the default 100 x 50 mm. Run with `UPDATE_FIXTURES=1` to (re)write the JSON
//! after reviewing the change (`tests/fixtures/README.md`).

mod common;

use std::path::{Path, PathBuf};

use common::Rng;
use phantompos_core::zpl::{
    Dpi, IncompleteFormat, Label, LabelConfig, MAX_PARAMS, ZplDecoded, ZplEvent, ZplOutput,
    ZplSession, parse_zpl, render_zpl,
};
use phantompos_core::{PrinterStatus, Reply, StatusReply, SuppressReason};
use serde::Serialize;
use serde_json::{Value, json};

fn zpl_dir() -> PathBuf {
    common::fixtures_dir().join("zpl")
}

fn zpl_fixtures() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(zpl_dir())
        .expect("zpl fixtures directory is readable")
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "zpl"))
        .collect();
    paths.sort();
    paths
}

fn config_for(path: &Path) -> (LabelConfig, PrinterStatus) {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let mut dpi = Dpi::Dpi203;
    let mut status = PrinterStatus::default();
    for tag in stem.split('.').skip(1) {
        if tag == "300dpi" {
            dpi = Dpi::Dpi300;
            continue;
        }
        for name in tag.split('+') {
            match name {
                "paperOut" => status.paper_out = true,
                "coverOpen" => status.cover_open = true,
                "offline" => status.offline = true,
                other => panic!("{}: unknown fixture tag {other:?}", path.display()),
            }
        }
    }
    (LabelConfig::from_mm(dpi, 100, 50), status)
}

/// A reply as recorded in the fixture JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct RecordedReply {
    request: String,
    #[serde(flatten)]
    reply: StatusReply,
}

/// Everything a stream produced through a [`ZplSession`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Run {
    commands: Vec<ZplDecoded>,
    labels: Vec<Label>,
    label_ends: Vec<u64>,
    replies: Vec<RecordedReply>,
    suppressed: Option<(SuppressReason, u64)>,
    incomplete: Option<IncompleteFormat>,
}

impl Run {
    fn record(&mut self, out: ZplOutput) {
        for event in out.events {
            match event {
                ZplEvent::LabelCompleted { label, end } => {
                    self.labels.push(label);
                    self.label_ends.push(end);
                }
                ZplEvent::Reply(Reply { request, reply }) => {
                    self.replies.push(RecordedReply { request, reply });
                }
                ZplEvent::FormatIncomplete(incomplete) => self.incomplete = Some(incomplete),
            }
        }
        if let Some(s) = out.suppressed {
            let bytes = self.suppressed.map_or(0, |(_, b)| b) + s.bytes;
            self.suppressed = Some((s.reason, bytes));
        }
        self.commands.extend(out.commands);
    }
}

/// Feeds `input` in chunks (lengths from `chunks`) to a [`ZplSession`] in
/// state `status`, as the backend does per socket read.
fn run_chunked(
    input: &[u8],
    chunks: &mut dyn FnMut() -> usize,
    config: LabelConfig,
    status: PrinterStatus,
) -> Run {
    let mut session = ZplSession::new(config, status);
    let mut run = Run::default();
    let mut rest = input;
    while !rest.is_empty() {
        let len = chunks().clamp(1, rest.len());
        let (chunk, tail) = rest.split_at(len);
        run.record(session.feed(chunk, status));
        rest = tail;
    }
    run.record(session.finish(status));
    run
}

fn run_whole(input: &[u8], config: LabelConfig, status: PrinterStatus) -> Run {
    let len = input.len().max(1);
    run_chunked(input, &mut || len, config, status)
}

#[test]
fn zpl_fixtures_match_expected_json() {
    let update = std::env::var_os("UPDATE_FIXTURES").is_some_and(|v| v != "0" && !v.is_empty());
    let fixtures = zpl_fixtures();
    assert!(!fixtures.is_empty(), "no ZPL fixtures found");
    let mut failures = Vec::new();
    for path in &fixtures {
        let input = std::fs::read(path).expect("fixture is readable");
        let (config, status) = config_for(path);
        let run = run_whole(&input, config, status);
        if status == PrinterStatus::default() {
            // The one-call API gives the same labels.
            let render = render_zpl(&parse_zpl(&input), config);
            assert_eq!(render.labels, run.labels, "{}", path.display());
            assert_eq!(render.incomplete, run.incomplete, "{}", path.display());
        }
        let mut actual = json!({ "dpi": config.dpi });
        if status != PrinterStatus::default() {
            actual["status"] = json!(status);
        }
        actual["commands"] = json!(run.commands);
        actual["labels"] = json!(run.labels);
        if let Some(incomplete) = run.incomplete {
            actual["incomplete"] = json!(incomplete);
        }
        if !run.replies.is_empty() {
            actual["replies"] = json!(run.replies);
        }
        if let Some((reason, bytes)) = run.suppressed {
            actual["suppressed"] = json!({ "reason": reason, "bytes": bytes });
        }
        let json_path = path.with_extension("json");
        if update {
            let mut text = serde_json::to_string_pretty(&actual).expect("serializable");
            text.push('\n');
            std::fs::write(&json_path, text).expect("fixture JSON is writable");
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&json_path) else {
            failures.push(format!(
                "{}: missing expected JSON (run with UPDATE_FIXTURES=1)",
                path.display()
            ));
            continue;
        };
        let expected: Value = serde_json::from_str(&text).expect("fixture JSON parses");
        if expected != actual {
            failures.push(format!(
                "{}: output differs from {} (run with UPDATE_FIXTURES=1 and review the diff)",
                path.display(),
                json_path.display()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Each label's byte range, replayed alone, prints the same label when it
/// does not depend on state from an earlier format.
#[test]
fn label_ranges_replay_their_label() {
    let path = zpl_dir().join("two_labels.zpl");
    let input = std::fs::read(&path).expect("fixture is readable");
    let (config, status) = config_for(&path);
    let run = run_whole(&input, config, status);
    let mut start = 0usize;
    for (label, end) in run.labels.iter().zip(&run.label_ends) {
        let end = usize::try_from(*end).expect("small");
        let range = input.get(start..end).expect("in range");
        let replay = run_whole(range, config, status);
        assert_eq!(replay.labels, vec![label.clone()]);
        start = end;
    }
}

#[test]
fn every_zpl_json_has_a_zpl() {
    for entry in std::fs::read_dir(zpl_dir()).expect("directory is readable") {
        let path = entry.expect("directory entry").path();
        if path.extension().is_some_and(|ext| ext == "json") {
            assert!(
                path.with_extension("zpl").exists(),
                "{} has no matching .zpl",
                path.display()
            );
        }
    }
}

#[test]
fn zpl_fixtures_are_independent_of_fragmentation() {
    for path in zpl_fixtures() {
        let input = std::fs::read(&path).expect("fixture is readable");
        let (config, status) = config_for(&path);
        let whole = run_whole(&input, config, status);
        for size in [1usize, 2, 3, 5, 7, 64] {
            let chunked = run_chunked(&input, &mut || size, config, status);
            assert_eq!(whole, chunked, "{}: chunks of {size}", path.display());
        }
        let mut rng = Rng::new(input.len() as u64 + 11);
        let random = run_chunked(&input, &mut || 1 + rng.below(16), config, status);
        assert_eq!(whole, random, "{}: random chunks", path.display());
    }
}

/// Random mixes of prefixes, command names, parameters and data.
fn zpl_biased(rng: &mut Rng) -> Vec<u8> {
    const PIECES: &[&[u8]] = &[
        b"^",
        b"~",
        b"XA",
        b"XZ",
        b"FO",
        b"FT",
        b"FD",
        b"FS",
        b"FH",
        b"A",
        b"D",
        b"0",
        b"N",
        b"R",
        b"CF",
        b"CI",
        b"28",
        b"13",
        b"PW",
        b"LL",
        b"LH",
        b"PQ",
        b"GB",
        b"BY",
        b"BC",
        b"HS",
        b"GF",
        b"FX",
        b"FW",
        b",",
        b"10",
        b"999999999999",
        b"0",
        b">",
        b";",
        b":",
        b"9",
        b"5",
        b"6",
        b"7",
        b"8",
        b"_",
        b"_5E",
        b"\r\n",
        b"\x80",
        b"\xc3",
        b"\xff",
        b"abc",
        b"Y",
        b"A",
        b"U",
    ];
    let len = rng.below(120);
    let mut out = Vec::new();
    for _ in 0..len {
        if rng.below(10) == 0 {
            out.push(rng.byte());
        } else {
            out.extend_from_slice(PIECES[rng.below(PIECES.len())]);
        }
    }
    out
}

#[test]
fn random_input_never_panics_and_is_lossless() {
    let mut rng = Rng::new(20_261_220);
    for i in 0..3000 {
        let input = if i % 3 == 0 {
            let len = rng.below(400);
            (0..len).map(|_| rng.byte()).collect::<Vec<u8>>()
        } else {
            zpl_biased(&mut rng)
        };
        let config = if i % 2 == 0 {
            LabelConfig::default()
        } else {
            LabelConfig::from_mm(Dpi::Dpi300, 50, 30)
        };
        let status = PrinterStatus {
            offline: i % 5 == 0,
            ..PrinterStatus::default()
        };
        let whole = run_whole(&input, config, status);
        let joined: Vec<u8> = whole
            .commands
            .iter()
            .flat_map(|d| d.bytes.iter().copied())
            .collect();
        assert_eq!(joined, input, "bytes lost or duplicated");
        let mut offset = 0u64;
        for item in &whole.commands {
            assert_eq!(item.offset, offset);
            assert!(item.bytes.len() <= MAX_PARAMS + 4);
            offset += item.bytes.len() as u64;
        }
        let split = run_chunked(&input, &mut || 1 + rng.below(9), config, status);
        assert_eq!(whole, split);
    }
}
