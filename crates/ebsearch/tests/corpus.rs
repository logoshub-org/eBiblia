// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Every chapter of the corpus's Bibles and commentaries (eBiblia-Corpus; ebsword's `tests/common`): what a search marks is
//! what the index finds. The words marks are looked for among are the indexed words, verse by verse; and a word of the
//! chapter searched for is marked in the text as the reader shows it, with every option on and with none. Without the
//! corpus, it says so and passes.

#[path = "../../ebsword/tests/common/mod.rs"]
mod common;

use ebsearch::{analysis, marks, Search};
use ebsword::{Conf, VerseModule};
use ebtext::{parse_chapter, search_items, searched_verses, ModuleFacts, ParsedText, Presentation, SourceType};
use std::path::{Path, PathBuf};

#[derive(Default)]
struct Tally {
    chapters: usize,
    marked: usize,
    numbers: usize,
    failures: Vec<String>,
}

fn words(text: &str) -> Vec<String> {
    analysis::words(text).into_iter().map(|(w, _, _)| w).collect()
}

fn check(tally: &mut Tally, what: &str, parsed: &ParsedText) {
    tally.chapters += 1;
    let mut fail = |problem: String| tally.failures.push(format!("{what}: {problem}"));
    let items = search_items(parsed);
    let verses = searched_verses(parsed);
    let indexed: Vec<Vec<String>> = items.iter().map(|v| words(&v.text)).filter(|w| !w.is_empty()).collect();
    let read: Vec<Vec<String>> = verses.iter().map(|v| words(&v.text)).filter(|w| !w.is_empty()).collect();
    if indexed != read {
        let first = indexed.iter().zip(&read).find(|(a, b)| a != b);
        return fail(format!("{} and {} verses; {first:?}", indexed.len(), read.len()));
    }
    let every = Presentation { strongs: true, morphology: true, verse_per_line: true, ..Presentation::default() };
    for options in [every, Presentation::words_only()] {
        let shown: Vec<u16> = parsed.present(&options).text.encode_utf16().collect();
        // a word from the middle of the chapter
        let middle = &indexed[indexed.len() / 2..];
        let word = middle.first().and_then(|verse| verse.get(verse.len() / 2));
        // ("da(5", a fault in a text, is typed as two words)
        if let Some(word) = word.filter(|w| !w.contains(['(', ')', '"', '“', '”', '„', '«', '»', ':'])) {
            let found = marks(parsed, &options, &Search::new(word));
            let mut runs = found.iter().map(|&(at, n)| String::from_utf16_lossy(&shown[at..at + n]));
            let whole = |run: &String| {
                let run = analysis::fold(run);
                // a marker may stand inside a word, which is then marked in parts: "Lord" and "’s"
                !run.is_empty() && (run.contains(word.as_str()) || word.contains(&run) || run.starts_with(['\'', '’']))
            };
            if found.is_empty() || !runs.all(|run| whole(&run)) {
                fail(format!("{word:?} marks {found:?}"));
            }
            tally.marked += found.len();
        }
        // the Strong's numbers words carry
        let of_words = ebtext::verse_texts(&parsed.present(&Presentation::words_only()));
        if let Some(number) = of_words.iter().flat_map(|v| &v.strongs).next() {
            let found = marks(parsed, &options, &Search { strongs: true, ..Search::new(&number.display()) });
            if found.is_empty() {
                fail(format!("{} is not marked", number.display()));
            }
            tally.numbers += found.len();
        }
    }
}

fn check_module(tally: &mut Tally, root: &Path, conf_path: &Path) {
    let conf = Conf::read(conf_path).unwrap();
    let driver = conf.get("ModDrv").unwrap_or("").to_ascii_lowercase();
    if !matches!(driver.as_str(), "ztext" | "zcom" | "rawtext" | "rawcom") {
        return;
    }
    let facts = ModuleFacts {
        source_type: SourceType::from_conf(conf.get("SourceType")),
        osis_q_to_tick: conf.get("OSISqToTick") != Some("false"),
    };
    let Ok(mut module) = VerseModule::open(root, conf_path) else { return };
    let books: Vec<_> = module.system.books.iter().map(|b| (b.osis, b.chapters())).collect();
    for (osis, chapters) in books {
        for chapter in 1..=chapters {
            let Ok(read) = module.chapter(osis, chapter) else { return };
            let text = |e: &ebsword::Entry| (e.start as usize, (e.start + e.len) as usize);
            let entries: Vec<(u32, &str)> =
                read.entries.iter().map(|e| (e.verse as u32, &read.text[text(e).0..text(e).1])).collect();
            if let Some(parsed) = parse_chapter(&entries, facts, driver.ends_with("com")) {
                check(tally, &format!("{} {osis} {chapter}", conf.name), &parsed);
            }
        }
    }
}

fn check_bible(tally: &mut Tally, folder: &Path) {
    let bible = ebtext::usfm::Bible::open(folder).unwrap();
    for file in &bible.books {
        let book = bible.book(file).unwrap();
        for &chapter in &file.chapters {
            let what = format!("{} {} {chapter}", folder.file_name().unwrap().to_string_lossy(), file.book.osis);
            check(tally, &what, &book.chapter(chapter).unwrap());
        }
    }
}

/// Every folder under `dir` that holds a mods.d or whose name is a USFM Bible's.
fn works(dir: &Path, out: &mut Vec<PathBuf>) {
    for path in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        if path.join("mods.d").is_dir() || path.to_string_lossy().ends_with("_usfm") {
            out.push(path);
        } else {
            works(&path, out);
        }
    }
}

#[test]
fn every_chapter_marks_what_its_index_finds() {
    let Some(corpus) = common::corpus() else { return };
    let mut list = Vec::new();
    works(&corpus.join("modules"), &mut list);
    let next = std::sync::Mutex::new(list);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let tallies: Vec<Tally> = std::thread::scope(|scope| {
        let work = || {
            let mut tally = Tally::default();
            loop {
                // taken out first: the lock is not held while the work is read
                let taken = next.lock().unwrap().pop();
                let Some(work) = taken else { break tally };
                if !work.join("mods.d").is_dir() {
                    check_bible(&mut tally, &work);
                    continue;
                }
                for conf in std::fs::read_dir(work.join("mods.d")).unwrap().flatten().map(|e| e.path()) {
                    if conf.extension().is_some_and(|x| x.eq_ignore_ascii_case("conf")) {
                        check_module(&mut tally, &work, &conf);
                    }
                }
            }
        };
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        workers.into_iter().map(|w| w.join().unwrap()).collect()
    });
    let sum = |of: fn(&Tally) -> usize| tallies.iter().map(of).sum::<usize>();
    let failures: Vec<&String> = tallies.iter().flat_map(|t| &t.failures).collect();
    eprintln!(
        "{} chapters, {} words and {} numbers marked, {} failed",
        sum(|t| t.chapters),
        sum(|t| t.marked),
        sum(|t| t.numbers),
        failures.len()
    );
    assert!(sum(|t| t.chapters) > 10_000);
    let shown: Vec<&str> = failures.iter().take(40).map(|f| f.as_str()).collect();
    assert!(failures.is_empty(), "{} failed:\n{}", failures.len(), shown.join("\n"));
}
