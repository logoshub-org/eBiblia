// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Every module and USFM Bible of the corpus (eBiblia-Corpus; ebsword's `tests/common`) against ebtext's accepted reading
//! of it: a line per chapter or entry with the hash of its dump (`tests/support`), saved in the corpus beside the module
//! (`expected/<Name>.text.gz`, `expected/usfm.text.gz`, or for eBible.org's zips `expected/<id>_usfm.text.gz`).
//! Beside each, the text's rules over every text the apps get of it (`<Name>.rules.gz`, `tests/support/rules.rs`), saved
//! first from ScriptureViewer 0.6.0's answers (`tools/save_rules.sh`). `EBTEXT_SAVE=1` saves the readings instead
//! (`cargo test --release -p ebtext --test corpus`). A chapter that differs is shown in full by
//! `examples/text_parity.rs --full`, a text whose rules differ by `examples/rules_parity.rs --full` (and the Swift's, while
//! it is there, by `tools/save_rules.sh --full`). Without the corpus, it says so and passes.
//!
//! The reading is the reference because no other program parses as ebtext does (`docs/ARCHITECTURE.md` §8).

#[path = "../../ebsword/tests/common/mod.rs"]
mod common;
mod support;

use std::path::{Path, PathBuf};
use support::rules::{self, SwordWork};
use support::{check_or_save, dumped, each_unit, each_usfm_chapter, hash_line, sword_facts, Unread};

#[derive(Default)]
struct Tally {
    same: usize,
    skipped: usize,
    units: usize,
    failures: Vec<String>,
}

impl Tally {
    /// ebtext's lines (or why the module is not read) against the reading saved at `expected`.
    fn check(&mut self, what: &str, ours: Result<String, Unread>, expected: &Path) {
        match ours {
            Err(Unread::Refused(_)) if !expected.exists() => self.skipped += 1,
            Err(Unread::Refused(e)) => {
                self.failures.push(format!("{what}: a reading is saved, but ebtext does not read it: {e}"))
            }
            Err(Unread::Failed(e)) => self.failures.push(format!("{what}: {e}")),
            Ok(ours) => {
                self.units += ours.lines().count();
                match check_or_save(expected, &ours) {
                    Ok(()) => self.same += 1,
                    Err(e) => self.failures.push(format!("{what}: {e}")),
                }
            }
        }
    }
}

/// A SWORD module's lines, as `text_parity` prints them, and its rules' lines.
fn sword_lines(root: &Path, conf_path: &Path) -> Result<(String, String), Unread> {
    let conf = ebsword::Conf::read(conf_path).unwrap();
    let module = sword_facts(&conf);
    let work = SwordWork::of(&conf, module.facts);
    let (mut lines, mut rule_lines) = (String::new(), String::new());
    each_unit(
        root,
        conf,
        &module,
        |_, _| true,
        |book, n, _, entries| {
            lines += &hash_line(book, n, &dumped(&module.name, module.facts, module.kind, entries));
            let texts =
                if book == "entry" { work.entry_texts(entries[0].1) } else { work.chapter_texts(book, n, entries) };
            for (variant, text) in texts {
                rule_lines += &rules::line(book, n, &variant, text.as_ref());
            }
        },
    )?;
    Ok((lines, rule_lines))
}

/// A USFM Bible's lines, as `text_parity --usfm` prints them, and its rules' lines; `name` is the Bible's as installed.
fn usfm_lines(folder: &Path, name: &str) -> Result<(String, String), Unread> {
    let mut lines = String::new();
    each_usfm_chapter(folder, |_, _| true, |book, chapter, d| lines += &hash_line(book, chapter, &d))
        .ok_or_else(|| Unread::Refused("no books".into()))?;
    let mut rule_lines = String::new();
    rules::each_usfm_text(folder, name, |book, n, variant, text| rule_lines += &rules::line(book, n, variant, text));
    Ok((lines, rule_lines))
}

/// The two readings, each against its saved file.
fn check_both(tally: &mut Tally, what: &str, ours: Result<(String, String), Unread>, text: &Path, rules: &Path) {
    tally.check(what, ours.clone().map(|o| o.0), text);
    tally.check(&format!("{what}, its rules"), ours.map(|o| o.1), rules);
}

/// Every conf of a module root whose driver the comparison reads (Bibles, commentaries and dictionaries).
fn check_root(root: &Path, expected: &Path, tally: &mut Tally) {
    let mut confs: Vec<PathBuf> = std::fs::read_dir(root.join("mods.d"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("conf")))
        .collect();
    confs.sort();
    for conf_path in confs {
        let conf = ebsword::Conf::read(&conf_path).unwrap();
        let driver = conf.get("ModDrv").unwrap_or("").to_ascii_lowercase();
        if !matches!(driver.as_str(), "ztext" | "zcom" | "rawtext" | "rawcom" | "rawld" | "rawld4" | "zld") {
            continue;
        }
        let what = format!("{} ({})", conf.name, root.display());
        let (text, rules) =
            (expected.join(format!("{}.text.gz", conf.name)), expected.join(format!("{}.rules.gz", conf.name)));
        check_both(tally, &what, sword_lines(root, &conf_path), &text, &rules);
    }
}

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

/// The files in `dir` whose names end in `suffix`, sorted.
fn ending(dir: &Path, suffix: &str) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|l| l.flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().ends_with(suffix)).collect())
        .unwrap_or_default();
    list.sort();
    list
}

/// One module or USFM Bible to check, with where its saved reading is.
enum Job {
    /// A module root (unzipped first when it is a zip), and the folder of its saved readings.
    Root { root: PathBuf, zipped: bool, expected: PathBuf },
    /// A USFM Bible's folder (unzipped first when it is a zip), and its saved reading.
    Usfm { folder: PathBuf, zipped: bool, expected: PathBuf },
}

impl Job {
    fn run(self) -> Tally {
        let mut tally = Tally::default();
        match self {
            Job::Root { root, zipped, expected } => {
                let unzipped = zipped.then(|| common::unzip(&root));
                check_root(unzipped.as_ref().map_or(&root, |u| &u.0), &expected, &mut tally);
            }
            Job::Usfm { folder, zipped, expected } => {
                let unzipped = zipped.then(|| common::unzip(&folder));
                let lines = usfm_lines(unzipped.as_ref().map_or(&folder, |u| &u.0), &rules::usfm_name(&folder));
                let rules = expected
                    .with_file_name(expected.file_name().unwrap().to_string_lossy().replace(".text.gz", ".rules.gz"));
                check_both(&mut tally, &format!("USFM {}", folder.display()), lines, &expected, &rules);
            }
        }
        tally
    }
}

#[test]
fn every_corpus_module_reads_as_accepted() {
    let Some(corpus) = common::corpus() else { return };
    let mut jobs = Vec::new();
    // the SWORD modules: the corpus's and the bundled ones
    let mut list = Vec::new();
    roots(&corpus.join("modules"), &mut list);
    assert!(!list.is_empty(), "no modules in {}", corpus.join("modules").display());
    for root in list {
        let expected = root.join("expected");
        jobs.push(Job::Root { root, zipped: false, expected });
    }
    let bundled = corpus.join("bundled");
    for zip in ending(&bundled, ".zip") {
        jobs.push(Job::Root { root: zip, zipped: true, expected: bundled.join("expected") });
    }
    // the USFM Bibles: the corpus's folders, and its copy of eBible.org's zips
    for folder in ending(&corpus.join("modules"), "_usfm") {
        let expected = folder.join("expected/usfm.text.gz");
        jobs.push(Job::Usfm { folder, zipped: false, expected });
    }
    let ebible = corpus.join("web/ebible.org/Scriptures");
    for zip in ending(&ebible, "_usfm.zip") {
        let stem = zip.file_stem().unwrap().to_string_lossy().to_string();
        jobs.push(Job::Usfm { folder: zip, zipped: true, expected: ebible.join(format!("expected/{stem}.text.gz")) });
    }
    // a thread a core, each taking the next job
    let jobs = std::sync::Mutex::new(jobs);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let tallies: Vec<Tally> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut tally = Tally::default();
                    loop {
                        // taken out first: the lock is not held while the job runs
                        let next = jobs.lock().unwrap().pop();
                        let Some(job) = next else { break };
                        let done = job.run();
                        tally.same += done.same;
                        tally.skipped += done.skipped;
                        tally.units += done.units;
                        tally.failures.extend(done.failures);
                    }
                    tally
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().unwrap()).collect()
    });
    let same: usize = tallies.iter().map(|t| t.same).sum();
    let units: usize = tallies.iter().map(|t| t.units).sum();
    let skipped: usize = tallies.iter().map(|t| t.skipped).sum();
    let mut failures: Vec<String> = tallies.into_iter().flat_map(|t| t.failures).collect();
    failures.sort();
    eprintln!("{same} as accepted ({units} chapters and entries), {skipped} not read, {} failed", failures.len());
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Every reference the corpus's USFM Bibles make, in a link (`\ref`, in the text or a note) or a note's `\xt`, read in the
/// Bible's own books: a link's target in the text names the verses its words do, and every reference names verses the Bible
/// has, but for those to books it lacks. Each book's USFM code names it ("JHN 3").
#[test]
fn every_usfm_reference_is_read() {
    use ebtext::{usfm::Bible, Attribute, Presentation};
    use ebversification::{verses_in, Verse, ENGLISH};

    let Some(corpus) = common::corpus() else { return };
    let (mut read, mut unread, mut apart) = (0, Vec::new(), Vec::new());
    for folder in ending(&corpus.join("modules"), "_usfm") {
        let id = folder.file_name().unwrap().to_string_lossy().to_string();
        let bible = Bible::open(&folder).unwrap();
        let books = bible.work_books();
        for lacking in ebversification::usfm_books::BOOKS.iter().filter(|k| books.iter().all(|b| b.osis != k.osis)) {
            for reference in [format!("{} 1:1", lacking.code), format!("{}.1.1", lacking.code)] {
                assert!(verses_in(&reference, &books, None, &ENGLISH).is_empty(), "{id} lacks {reference}");
            }
        }
        for file in &bible.books {
            let Some(book) = books.iter().position(|b| b.osis == file.book.osis) else { continue };
            let parsed = bible.book(file).unwrap();
            for &chapter in &file.chapters {
                let coded = verses_in(&format!("{} {chapter}", file.book.code), &books, None, &ENGLISH);
                let verseless = !file.last_verses.contains_key(&chapter); // "Chapter 20 omitted at this stage" (engnna)
                assert!(
                    verseless || coded.first().is_some_and(|v| v.book == book),
                    "{id}: {} {chapter}",
                    file.book.code
                );
                let from = Some(Verse { book, chapter: chapter as u16, verse: 1 });
                let mut verses = |reference: &str| {
                    let found = verses_in(reference, &books, from, &ENGLISH);
                    read += 1;
                    if found.is_empty() {
                        unread.push(format!("{id} {} {chapter}: {reference}", file.book.osis));
                    }
                    found
                };
                let text = parsed.chapter(chapter).unwrap().present(&Presentation::default());
                let units: Vec<u16> = text.text.encode_utf16().collect();
                for span in &text.spans {
                    let Attribute::Link(target) = &span.attribute else { continue };
                    let Some(target) = target.strip_prefix("passage:") else { continue };
                    let words = String::from_utf16_lossy(&units[span.start..span.start + span.length]);
                    if verses(target) != verses(&words) {
                        apart.push(format!("{id} {} {chapter}: {words} | {target}", file.book.osis));
                    }
                }
                for reference in text.notes.iter().flat_map(|n| &n.references) {
                    verses(reference);
                }
            }
        }
    }
    eprintln!("{read} references read");
    assert!(read > 10_000, "only {read}");
    assert!(apart.is_empty(), "{}", apart.join("\n"));
    // LXX2012 is an Old Testament whose notes name the New; Numanggang (nop) lacks Exodus (Kisim Bek) and Numbers (Wokplis);
    // the BSB's footnotes name books outside its canon; the 1610 Douay-Rheims abbreviates as it was printed ("Esa. 7",
    // "3. Reg. 8"), which is not read yet
    let expected = |r: &&String| {
        let outside = ["1 Esdras ", "1ES ", "1 Enoch ", "Jasher "];
        r.contains("lxx2012_usfm")
            || r.starts_with("douay-rheims-1610_usfm ")
            || (r.to_lowercase().starts_with("bsb_") && outside.iter().any(|b| r.contains(&format!(": {b}"))))
            || (r.starts_with("nop_usfm") && (r.contains("Kisim Bek") || r.contains("Wokplis")))
    };
    let others: Vec<&String> = unread.iter().filter(|r| !expected(r)).collect();
    assert!(others.is_empty(), "{others:#?}");
}
