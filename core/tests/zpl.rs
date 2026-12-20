//! ZPL golden fixtures, fragmentation and robustness.
//!
//! Every `tests/fixtures/zpl/<name>.zpl` must match `<name>.json`:
//! `{ "dpi", "commands", "labels" }`, plus `"incomplete"` when the stream
//! leaves a format open. A `300dpi` tag in the name (`name.300dpi.zpl`)
//! renders at 300 dpi; anything else at 203 dpi. The label profile is the
//! default 100 x 50 mm. Run with `UPDATE_FIXTURES=1` to (re)write the JSON
//! after reviewing the change (`tests/fixtures/README.md`).

mod common;

use std::path::{Path, PathBuf};

use common::Rng;
use phantompos_core::zpl::{
    Dpi, LabelBuilder, LabelConfig, MAX_PARAMS, ZplDecoded, ZplParser, ZplRender, render_zpl,
};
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

fn config_for(path: &Path) -> LabelConfig {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let mut dpi = Dpi::Dpi203;
    for tag in stem.split('.').skip(1) {
        match tag {
            "300dpi" => dpi = Dpi::Dpi300,
            other => panic!("{}: unknown fixture tag {other:?}", path.display()),
        }
    }
    LabelConfig::from_mm(dpi, 100, 50)
}

/// Feeds `input` in chunks (lengths from `chunks`), as the backend does per
/// socket read, building labels as commands arrive.
fn run_chunked(
    input: &[u8],
    chunks: &mut dyn FnMut() -> usize,
    config: LabelConfig,
) -> (Vec<ZplDecoded>, ZplRender) {
    let mut parser = ZplParser::new();
    let mut builder = LabelBuilder::new(config);
    let mut commands = Vec::new();
    let mut render = ZplRender::default();
    let mut rest = input;
    while !rest.is_empty() {
        let len = chunks().clamp(1, rest.len());
        let (chunk, tail) = rest.split_at(len);
        let batch = parser.feed(chunk);
        render.labels.extend(builder.apply_all(&batch));
        commands.extend(batch);
        rest = tail;
    }
    let batch = parser.finish();
    render.labels.extend(builder.apply_all(&batch));
    commands.extend(batch);
    render.incomplete = builder.finish();
    (commands, render)
}

fn run_whole(input: &[u8], config: LabelConfig) -> (Vec<ZplDecoded>, ZplRender) {
    let commands = phantompos_core::zpl::parse_zpl(input);
    let render = render_zpl(&commands, config);
    (commands, render)
}

#[test]
fn zpl_fixtures_match_expected_json() {
    let update = std::env::var_os("UPDATE_FIXTURES").is_some_and(|v| v != "0" && !v.is_empty());
    let fixtures = zpl_fixtures();
    assert!(!fixtures.is_empty(), "no ZPL fixtures found");
    let mut failures = Vec::new();
    for path in &fixtures {
        let input = std::fs::read(path).expect("fixture is readable");
        let config = config_for(path);
        let (commands, render) = run_whole(&input, config);
        let mut actual = json!({
            "dpi": config.dpi,
            "commands": commands,
            "labels": render.labels,
        });
        if let Some(incomplete) = render.incomplete {
            actual["incomplete"] = json!(incomplete);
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
        let config = config_for(&path);
        let whole = run_whole(&input, config);
        for size in [1usize, 2, 3, 5, 7, 64] {
            let chunked = run_chunked(&input, &mut || size, config);
            assert_eq!(whole, chunked, "{}: chunks of {size}", path.display());
        }
        let mut rng = Rng::new(input.len() as u64 + 11);
        let random = run_chunked(&input, &mut || 1 + rng.below(16), config);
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
        let whole = run_whole(&input, config);
        let joined: Vec<u8> = whole
            .0
            .iter()
            .flat_map(|d| d.bytes.iter().copied())
            .collect();
        assert_eq!(joined, input, "bytes lost or duplicated");
        let mut offset = 0u64;
        for item in &whole.0 {
            assert_eq!(item.offset, offset);
            assert!(item.bytes.len() <= MAX_PARAMS + 4);
            offset += item.bytes.len() as u64;
        }
        let split = run_chunked(&input, &mut || 1 + rng.below(9), config);
        assert_eq!(whole, split);
    }
}
