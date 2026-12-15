// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Every module of the corpus (tests/common) read as SWORD read it, without SWORD: SWORD's reading of each is saved
//! beside it (`<root>/expected/`, and `bundled/expected/` for the bundled zips) by `tools/parity_corpus.sh --save`. A
//! Bible or commentary is compared entry by entry with mod2imp's export; a dictionary's walk, keys and lookups with
//! sword_probe's. A module ebsword refuses (`<Name>.refused`) must still be refused. Without the corpus, it says so and
//! passes.

mod common;

use ebsword::parity::{compare_verses, lex_entries, lex_keys, lex_walk};
use ebsword::{Conf, LexModule, VerseModule};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Every folder under `dir` that holds a mods.d, sorted.
fn roots(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(list) = std::fs::read_dir(dir) else { return };
    let mut dirs: Vec<PathBuf> = list.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    for d in dirs {
        if d.join("mods.d").is_dir() {
            out.push(d);
        } else {
            roots(&d, out);
        }
    }
}

/// A saved reading, gunzipped; None when it was not saved.
fn saved(dir: &Path, file: &str) -> Option<Vec<u8>> {
    let bytes = std::fs::read(dir.join(format!("{file}.gz"))).ok()?;
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(&bytes[..]).read_to_end(&mut out).unwrap_or_else(|e| panic!("{file}.gz: {e}"));
    Some(out)
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap()
}

#[derive(Default)]
struct Tally {
    same: usize,
    refused: usize,
    failures: Vec<String>,
}

/// Every conf of a module root against the readings saved in `expected`.
fn check_root(root: &Path, expected: &Path, tally: &mut Tally) {
    let mut confs: Vec<PathBuf> = std::fs::read_dir(root.join("mods.d"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("conf")))
        .collect();
    confs.sort();
    for conf_path in confs {
        let conf = Conf::read(&conf_path).unwrap();
        let name = conf.name.clone();
        let at = format!("{} ({})", name, root.display());
        let refused = expected.join(format!("{name}.refused")).exists();
        match conf.get("ModDrv").unwrap_or("").to_ascii_lowercase().as_str() {
            "ztext" | "zcom" | "rawtext" | "rawcom" => {
                let opened = VerseModule::open(root, &conf_path);
                if refused {
                    match opened {
                        Err(e) if e.to_string().contains("not supported") => tally.refused += 1,
                        _ => tally.failures.push(format!("{at}: SWORD's reading says refused, but it opens")),
                    }
                    continue;
                }
                let Some(imp) = saved(expected, &format!("{name}.imp")) else {
                    tally.failures.push(format!("{at}: no saved reading (run tools/parity_corpus.sh --save)"));
                    continue;
                };
                let mut m = match opened {
                    Ok(m) => m,
                    Err(e) => {
                        tally.failures.push(format!("{at}: cannot open: {e}"));
                        continue;
                    }
                };
                match compare_verses(&mut m, &imp) {
                    Ok(report) if report.differ.is_empty() => tally.same += 1,
                    Ok(report) => tally.failures.push(format!("{at}: {report}\n  {}", report.differ[0])),
                    Err(e) => tally.failures.push(format!("{at}: cannot read: {e}")),
                }
            }
            "rawld" | "rawld4" | "zld" => {
                let open = || LexModule::open(root, &conf_path);
                if refused {
                    match open() {
                        Err(e) if e.to_string().contains("not supported") => tally.refused += 1,
                        _ => tally.failures.push(format!("{at}: SWORD's reading says refused, but it opens")),
                    }
                    continue;
                }
                let read = |kind: &str| saved(expected, &format!("{name}.{kind}")).map(text);
                let (Some(walk), Some(keys), Some(entries), Some(lookups)) =
                    (read("walk"), read("keys"), read("entries"), read("lookups"))
                else {
                    tally.failures.push(format!("{at}: no saved reading (run tools/parity_corpus.sh --save)"));
                    continue;
                };
                let ours = (|| {
                    Ok::<_, ebsword::Error>((
                        lex_walk(&mut open()?)?,
                        lex_keys(&mut open()?)?,
                        lex_entries(&mut open()?, &lookups),
                    ))
                })();
                match ours {
                    Ok((w, k, e)) => {
                        let differ: Vec<&str> = [("walk", w == walk), ("keys", k == keys), ("entries", e == entries)]
                            .iter()
                            .filter(|(_, same)| !same)
                            .map(|(kind, _)| *kind)
                            .collect();
                        if differ.is_empty() {
                            tally.same += 1;
                        } else {
                            tally.failures.push(format!("{at}: differs from SWORD in {}", differ.join(", ")));
                        }
                    }
                    Err(e) => tally.failures.push(format!("{at}: cannot read: {e}")),
                }
            }
            _ => {} // a driver ebsword does not read
        }
    }
}

#[test]
fn every_corpus_module_reads_as_sword_reads_it() {
    let Some(corpus) = common::corpus() else { return };
    let mut tally = Tally::default();
    let mut list = Vec::new();
    roots(&corpus.join("modules"), &mut list);
    assert!(!list.is_empty(), "no modules in {}", corpus.join("modules").display());
    for root in &list {
        check_root(root, &root.join("expected"), &mut tally);
    }
    let bundled = corpus.join("bundled");
    let mut zips: Vec<PathBuf> = std::fs::read_dir(&bundled)
        .map(|l| l.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "zip")).collect())
        .unwrap_or_default();
    zips.sort();
    for zip in zips {
        let unzipped = common::unzip(&zip);
        check_root(&unzipped.0, &bundled.join("expected"), &mut tally);
    }
    eprintln!("{} the same as SWORD, {} refused, {} failed", tally.same, tally.refused, tally.failures.len());
    assert!(tally.failures.is_empty(), "\n{}", tally.failures.join("\n"));
}
