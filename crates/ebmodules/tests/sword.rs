// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The conf fixtures read as SWORD 1.9 read them (`tools/make_fixtures.sh` saved its reading in `tests/fixtures/expected`):
//! which files are confs, sections, names, keys and values, continuation lines and SWORD's misread backslashes. Offline.

use std::path::{Path, PathBuf};

use ebmodules::{parity, Library};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn check(name: &str) {
    let root = fixtures().join(name);
    let ours = parity::dump(&Library::open(&root).unwrap());
    let sword = std::fs::read_to_string(fixtures().join("expected").join(format!("{name}.txt"))).unwrap();
    if ours != sword {
        let diff: Vec<String> = sword
            .lines()
            .zip(ours.lines())
            .filter(|(a, b)| a != b)
            .take(5)
            .map(|(a, b)| format!("SWORD: {a}\nours:  {b}"))
            .collect();
        panic!(
            "{name} differs from SWORD's reading ({} lines against {}):\n{}",
            sword.lines().count(),
            ours.lines().count(),
            diff.join("\n")
        );
    }
}

#[test]
fn which_files_and_sections_are_modules() {
    check("loading");
}

#[test]
fn keys_values_comments_and_odd_lines() {
    check("lines");
}

#[test]
fn continuation_lines_and_misread_backslashes() {
    check("continuation");
}
