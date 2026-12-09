// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! ebtext against ScriptureViewer's own reading, saved beside the fixtures (`tools/make_fixtures.sh`): every chapter
//! or entry of each fixture parsed, presented and dumped as ScriptureViewer 0.3.1 did it, byte for byte. The whole
//! local test set is compared by `tools/parity_text.sh`.

mod support;

use std::path::Path;
use support::RawModule;

#[test]
fn fixtures_read_as_scripture_viewer_reads_them() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut checked = 0;
    let mut failures = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "raw") {
            continue;
        }
        let module = RawModule::parse(&std::fs::read(&path).unwrap());
        let ours = module.dumps();
        let expected = std::fs::read_to_string(path.with_extension("sv")).unwrap();
        if ours != expected {
            let line = ours.lines().zip(expected.lines()).position(|(a, b)| a != b).unwrap_or(0);
            failures.push(format!(
                "{}: first difference at line {}\n  ours: {}\n  ScriptureViewer: {}",
                path.display(),
                line + 1,
                ours.lines().nth(line).unwrap_or(""),
                expected.lines().nth(line).unwrap_or("")
            ));
        }
        checked += 1;
    }
    assert!(checked >= 14, "only {checked} fixtures");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn usfm_sample_reads_as_scripture_viewer_reads_it() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let ours = support::usfm_dumps(&dir.join("usfm-sample"));
    let expected = std::fs::read_to_string(dir.join("usfm-sample.sv")).unwrap();
    if ours != expected {
        let line = ours.lines().zip(expected.lines()).position(|(a, b)| a != b).unwrap_or(0);
        panic!(
            "first difference at line {}\n  ours: {}\n  ScriptureViewer: {}",
            line + 1,
            ours.lines().nth(line).unwrap_or(""),
            expected.lines().nth(line).unwrap_or("")
        );
    }
    assert_eq!(ours.matches("\n== ").count() + 1, 5, "Genesis 1–2, Psalms 3–4, Matthew 1");
}
