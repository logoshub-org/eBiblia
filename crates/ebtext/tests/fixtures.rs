// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! The fixtures against ebtext's accepted reading of them, saved beside them (`<name>.dump`): every chapter or entry of
//! each parsed, presented and dumped, byte for byte. `tools/make_fixtures.sh` remakes the fixtures and saves the reading
//! (`EBTEXT_SAVE=1`); a change to it is reviewed in its diff. The corpus is checked the same way by `tests/corpus.rs`.

mod support;

use std::path::Path;
use support::{check_or_save, RawModule};

#[test]
fn fixtures_read_as_accepted() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut checked = 0;
    let mut failures = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "raw") {
            continue;
        }
        let module = RawModule::parse(&std::fs::read(&path).unwrap());
        if let Err(e) = check_or_save(&path.with_extension("dump"), &module.dumps()) {
            failures.push(format!("{}: {e}", path.display()));
        }
        checked += 1;
    }
    assert!(checked >= 14, "only {checked} fixtures");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn usfm_sample_reads_as_accepted() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let ours = support::usfm_dumps(&dir.join("usfm-sample"));
    assert_eq!(ours.matches("\n== ").count() + 1, 5, "Genesis 1–2, Psalms 3–4, Matthew 1");
    if let Err(e) = check_or_save(&dir.join("usfm-sample.dump"), &ours) {
        panic!("{e}");
    }
}
