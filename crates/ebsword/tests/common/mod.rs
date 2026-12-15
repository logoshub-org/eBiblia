// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The test corpus (the eBiblia-Corpus repository): EBIBLIA_CORPUS, or eBiblia-Corpus beside this repository. Without
//! it, a test that needs it says so and passes; with it, every module a test names must be there.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// The corpus's folder, or None (and a note) when it is not on this machine. EBIBLIA_CORPUS naming a folder that is not
/// there is a failure, not a skip.
pub fn corpus() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("EBIBLIA_CORPUS") {
        let dir = PathBuf::from(dir);
        assert!(dir.is_dir(), "EBIBLIA_CORPUS: {} is not a folder", dir.display());
        return Some(dir);
    }
    let beside = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../eBiblia-Corpus");
    if beside.is_dir() {
        return Some(beside);
    }
    eprintln!("skipped: no corpus (set EBIBLIA_CORPUS, or put eBiblia-Corpus beside this repository)");
    None
}

/// A path in the corpus; None when there is no corpus. A path the corpus does not hold fails the test.
pub fn in_corpus(rel: &str) -> Option<PathBuf> {
    let path = corpus()?.join(rel);
    assert!(path.exists(), "{} is not in the corpus: is the corpus current?", path.display());
    Some(path)
}

/// One of the corpus's bundled zips (PocketSword's bundled modules) unzipped into a fresh temporary folder, removed when
/// dropped; None when there is no corpus.
pub fn bundled(name: &str) -> Option<Unzipped> {
    let zip = in_corpus(&format!("bundled/{name}.zip"))?;
    Some(unzip(&zip))
}

pub struct Unzipped(pub PathBuf);

impl Drop for Unzipped {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

pub fn unzip(zip: &Path) -> Unzipped {
    let stem = zip.file_stem().unwrap().to_string_lossy();
    let root = std::env::temp_dir().join(format!("ebsword-{stem}-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let status = std::process::Command::new("unzip").args(["-q", "-o"]).arg(zip).arg("-d").arg(&root).status().unwrap();
    assert!(status.success(), "unzip {}", zip.display());
    Unzipped(root)
}
