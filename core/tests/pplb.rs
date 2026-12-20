//! PPLB golden fixtures, fragmentation and robustness.
//!
//! Every `tests/fixtures/pplb/<name>.prn` must match `<name>.json`:
//! `{ "dpi", "commands", "labels" }`, plus `"status"` (when not the normal
//! state) and `"suppressed"` when it is not empty. Every stream runs
//! through a `PplbSession`. A `300dpi` tag in the name (`name.300dpi.prn`)
//! renders at 300 dpi, anything else at 203 dpi; a tag of `paperOut`,
//! `coverOpen` and/or `offline` joined by `+` runs the stream in that
//! state. The label profile is the default 100 x 50 mm. Run with
//! `UPDATE_FIXTURES=1` to (re)write the JSON after reviewing the change
//! (`tests/fixtures/README.md`).

mod common;

use std::path::{Path, PathBuf};

use common::Rng;
use phantompos_core::pplb::{
    MAX_GRAPHIC, MAX_LINE, PplbDecoded, PplbEvent, PplbOutput, PplbSession, parse_pplb, render_pplb,
};
use phantompos_core::zpl::{Dpi, Label, LabelConfig};
use phantompos_core::{PrinterStatus, SuppressReason};
use serde_json::{Value, json};

fn pplb_dir() -> PathBuf {
    common::fixtures_dir().join("pplb")
}

fn pplb_fixtures() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(pplb_dir())
        .expect("pplb fixtures directory is readable")
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "prn"))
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

/// Everything a stream produced through a [`PplbSession`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Run {
    commands: Vec<PplbDecoded>,
    labels: Vec<Label>,
    label_ends: Vec<u64>,
    suppressed: Option<(SuppressReason, u64)>,
}

impl Run {
    fn record(&mut self, out: PplbOutput) {
        for event in out.events {
            match event {
                PplbEvent::LabelCompleted { label, end } => {
                    self.labels.push(label);
                    self.label_ends.push(end);
                }
            }
        }
        if let Some(s) = out.suppressed {
            let bytes = self.suppressed.map_or(0, |(_, b)| b) + s.bytes;
            self.suppressed = Some((s.reason, bytes));
        }
        self.commands.extend(out.commands);
    }
}

/// Feeds `input` in chunks (lengths from `chunks`) to a [`PplbSession`] in
/// state `status`, as the backend does per socket read.
fn run_chunked(
    input: &[u8],
    chunks: &mut dyn FnMut() -> usize,
    config: LabelConfig,
    status: PrinterStatus,
) -> Run {
    let mut session = PplbSession::new(config, status);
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
fn pplb_fixtures_match_expected_json() {
    let update = std::env::var_os("UPDATE_FIXTURES").is_some_and(|v| v != "0" && !v.is_empty());
    let fixtures = pplb_fixtures();
    assert!(!fixtures.is_empty(), "no PPLB fixtures found");
    let mut failures = Vec::new();
    for path in &fixtures {
        let input = std::fs::read(path).expect("fixture is readable");
        let (config, status) = config_for(path);
        let run = run_whole(&input, config, status);
        if status == PrinterStatus::default() {
            // The one-call API gives the same labels.
            let labels = render_pplb(&parse_pplb(&input), config);
            assert_eq!(labels, run.labels, "{}", path.display());
        }
        let mut actual = json!({ "dpi": config.dpi });
        if status != PrinterStatus::default() {
            actual["status"] = json!(status);
        }
        actual["commands"] = json!(run.commands);
        actual["labels"] = json!(run.labels);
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

/// The PPLB test labels have the geometry of their ZPL twins: same size,
/// frame, separator and barcode bars, and text at the same origins.
#[test]
fn test_labels_match_the_zpl_geometry() {
    use phantompos_core::zpl::{LabelElement, ZplSession};

    fn shapes(label: &Label) -> Vec<String> {
        label
            .elements
            .iter()
            .filter_map(|e| match e {
                LabelElement::Box {
                    x,
                    y,
                    width,
                    height,
                    ..
                } => Some(format!("box {x},{y} {width}x{height}")),
                LabelElement::Barcode {
                    x,
                    y,
                    width,
                    height,
                    data,
                    ..
                } => Some(format!("bars {x},{y} {width}x{height} {data}")),
                LabelElement::Text { .. } => None,
            })
            .collect()
    }

    for name in [
        "test_label_100x50",
        "test_label_100x50.300dpi",
        "test_label_100x150",
        "test_label_100x150.300dpi",
    ] {
        let pplb_path = pplb_dir().join(format!("{name}.prn"));
        let zpl_path = common::fixtures_dir()
            .join("zpl")
            .join(format!("{name}.zpl"));
        let (config, status) = config_for(&pplb_path);
        let pplb = run_whole(
            &std::fs::read(&pplb_path).expect("readable"),
            config,
            status,
        );
        let mut session = ZplSession::new(config, status);
        let mut zpl_labels = Vec::new();
        for out in [
            session.feed(&std::fs::read(&zpl_path).expect("readable"), status),
            session.finish(status),
        ] {
            for event in out.events {
                if let phantompos_core::zpl::ZplEvent::LabelCompleted { label, .. } = event {
                    zpl_labels.push(label);
                }
            }
        }
        let (p, z) = (&pplb.labels[0], &zpl_labels[0]);
        assert_eq!(
            (p.width, p.height, p.dpi),
            (z.width, z.height, z.dpi),
            "{name}"
        );
        let text_origins = |label: &Label| -> Vec<(i32, i32)> {
            label
                .elements
                .iter()
                .filter_map(|e| match e {
                    LabelElement::Text { x, y, .. } => Some((*x, *y)),
                    _ => None,
                })
                .collect()
        };
        if name.starts_with("test_label_100x50") {
            // Same frame and line, same bars, same text origins.
            assert_eq!(shapes(p), shapes(z), "{name}");
            assert_eq!(text_origins(p), text_origins(z), "{name}");
        } else {
            // The ZPL twin has a rounded box; compare the bars and the frame.
            let (ps, zs) = (shapes(p), shapes(z));
            assert_eq!(ps.first(), zs.first(), "{name}: frame");
            assert_eq!(ps.last(), zs.last(), "{name}: bars");
        }
    }
}

/// Each label's byte range, replayed alone, prints the same label when it
/// does not depend on state from an earlier label.
#[test]
fn label_ranges_replay_their_label() {
    let path = pplb_dir().join("reference_point.prn");
    let input = std::fs::read(&path).expect("fixture is readable");
    let (config, status) = config_for(&path);
    let run = run_whole(&input, config, status);
    assert_eq!(run.labels.len(), 2);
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
fn every_pplb_json_has_a_prn() {
    for entry in std::fs::read_dir(pplb_dir()).expect("directory is readable") {
        let path = entry.expect("directory entry").path();
        if path.extension().is_some_and(|ext| ext == "json") {
            assert!(
                path.with_extension("prn").exists(),
                "{} has no matching .prn",
                path.display()
            );
        }
    }
}

#[test]
fn pplb_fixtures_are_independent_of_fragmentation() {
    for path in pplb_fixtures() {
        let input = std::fs::read(&path).expect("fixture is readable");
        let (config, status) = config_for(&path);
        let whole = run_whole(&input, config, status);
        for size in [1usize, 2, 3, 5, 7, 64] {
            let chunked = run_chunked(&input, &mut || size, config, status);
            assert_eq!(whole, chunked, "{}: chunks of {size}", path.display());
        }
        let mut rng = Rng::new(input.len() as u64 + 13);
        let random = run_chunked(&input, &mut || 1 + rng.below(16), config, status);
        assert_eq!(whole, random, "{}: random chunks", path.display());
    }
}

/// Random mixes of command names, parameters, quotes and data.
fn pplb_biased(rng: &mut Rng) -> Vec<u8> {
    const PIECES: &[&[u8]] = &[
        b"N",
        b"P",
        b"q",
        b"Q",
        b"R",
        b"A",
        b"B",
        b"b",
        b"I",
        b"X",
        b"LO",
        b"LW",
        b"LE",
        b"GW",
        b"FS",
        b"FE",
        b"D",
        b"Z",
        b"JF",
        b";",
        b",",
        b"\"",
        b"\\",
        b"10",
        b"0",
        b"1",
        b"1A",
        b"1C",
        b"3",
        b"5",
        b"8",
        b"B24",
        b"999999999",
        b"-4",
        b"\r\n",
        b"\n",
        b"\x80",
        b"\xe7",
        b"\xff",
        b"abc",
        b"R",
        b"N",
        b"V01",
        b"C0",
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
    let mut rng = Rng::new(20_261_221);
    for i in 0..3000 {
        let input = if i % 3 == 0 {
            let len = rng.below(400);
            (0..len).map(|_| rng.byte()).collect::<Vec<u8>>()
        } else {
            pplb_biased(&mut rng)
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
            assert!(item.bytes.len() as u64 <= MAX_LINE as u64 + MAX_GRAPHIC + 2);
            offset += item.bytes.len() as u64;
        }
        let split = run_chunked(&input, &mut || 1 + rng.below(9), config, status);
        assert_eq!(whole, split);
    }
}
