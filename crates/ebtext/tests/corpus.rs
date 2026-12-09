// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! Every module and USFM Bible of the corpus (eBiblia-Corpus; ebsword's `tests/common`) parsed as ScriptureViewer 0.3.3
//! parsed it, without ScriptureViewer: its reading of each, a line per chapter or entry with the hash of the dump
//! (`tests/support`), is saved in the corpus by `tools/parity_text.sh --save`. A difference is shown in full by
//! `tools/parity_text.sh` itself. Without the corpus, it says so and passes.

#[path = "../../ebsword/tests/common/mod.rs"]
mod common;
mod support;

use std::io::Read;
use std::path::{Path, PathBuf};
use support::{dumped, each_unit, each_usfm_chapter, hash_line, sword_facts, Unread};

/// A saved reading, gunzipped; None when it was not saved.
fn saved(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let mut out = String::new();
    flate2::read::GzDecoder::new(&bytes[..])
        .read_to_string(&mut out)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    Some(out)
}

#[derive(Default)]
struct Tally {
    same: usize,
    skipped: usize,
    units: usize,
    failures: Vec<String>,
}

impl Tally {
    /// ebtext's lines (None: not read) against ScriptureViewer's saved at `expected`.
    fn check(&mut self, what: &str, ours: Result<String, Unread>, expected: &Path) {
        let theirs = saved(expected);
        match (ours, theirs) {
            (Err(Unread::Refused(_)), None) => self.skipped += 1,
            (Err(Unread::Refused(e)), Some(_)) => self
                .failures
                .push(format!("{what}: ScriptureViewer's reading is saved, but ebtext does not read it: {e}")),
            (Err(Unread::Failed(e)), _) => self.failures.push(format!("{what}: {e}")),
            (Ok(_), None) => self.failures.push(format!(
                "{what}: no saved reading at {} (run crates/ebtext/tools/parity_text.sh --save)",
                expected.display()
            )),
            (Ok(ours), Some(theirs)) => {
                self.units += ours.lines().count();
                if ours == theirs {
                    self.same += 1;
                } else {
                    let differ: Vec<String> = ours
                        .lines()
                        .zip(theirs.lines())
                        .filter(|(a, b)| a != b)
                        .map(|(a, _)| a.rsplit_once('\t').map_or(a, |(unit, _)| unit).replace('\t', " "))
                        .collect();
                    self.failures.push(format!(
                        "{what}: {} of {} chapters or entries differ (first: {}); {} lines here, {} in ScriptureViewer's",
                        differ.len(),
                        ours.lines().count(),
                        differ.first().map_or("-", String::as_str),
                        ours.lines().count(),
                        theirs.lines().count()
                    ));
                }
            }
        }
    }
}

/// A SWORD module's lines, as `text_parity` prints them.
fn sword_lines(root: &Path, conf_path: &Path) -> Result<String, Unread> {
    let conf = ebsword::Conf::read(conf_path).unwrap();
    let module = sword_facts(&conf);
    let mut lines = String::new();
    each_unit(
        root,
        conf,
        &module,
        |_, _| true,
        |book, n, _, entries| {
            lines += &hash_line(book, n, &dumped(&module.name, module.facts, module.kind, entries));
        },
    )?;
    Ok(lines)
}

/// A USFM Bible's lines, as `text_parity --usfm` prints them.
fn usfm_lines(folder: &Path) -> Result<String, Unread> {
    let mut lines = String::new();
    each_usfm_chapter(folder, |_, _| true, |book, chapter, d| lines += &hash_line(book, chapter, &d))
        .ok_or_else(|| Unread::Refused("no books".into()))?;
    Ok(lines)
}

/// Every conf of a module root whose driver the comparison reads (as `parity_text.sh` chooses them).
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
        tally.check(&what, sword_lines(root, &conf_path), &expected.join(format!("{}.sv.gz", conf.name)));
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
                let lines = usfm_lines(unzipped.as_ref().map_or(&folder, |u| &u.0));
                tally.check(&format!("USFM {}", folder.display()), lines, &expected);
            }
        }
        tally
    }
}

#[test]
fn every_corpus_module_parses_as_scripture_viewer_parses_it() {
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
        let expected = folder.join("expected/usfm.sv.gz");
        jobs.push(Job::Usfm { folder, zipped: false, expected });
    }
    let ebible = corpus.join("web/ebible.org/Scriptures");
    for zip in ending(&ebible, "_usfm.zip") {
        let stem = zip.file_stem().unwrap().to_string_lossy().to_string();
        jobs.push(Job::Usfm { folder: zip, zipped: true, expected: ebible.join(format!("expected/{stem}.sv.gz")) });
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
    eprintln!(
        "{same} the same as ScriptureViewer ({units} chapters and entries), {skipped} not read, {} failed",
        failures.len()
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
