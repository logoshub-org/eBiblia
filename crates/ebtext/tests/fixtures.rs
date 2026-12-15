// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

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

/// A copy of the USFM sample in a scratch folder.
fn sample_copy(name: &str) -> std::path::PathBuf {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/usfm-sample");
    let to = std::env::temp_dir().join(format!("ebtext-compact-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&to);
    std::fs::create_dir_all(&to).unwrap();
    for entry in std::fs::read_dir(&from).unwrap() {
        let path = entry.unwrap().path();
        std::fs::copy(&path, to.join(path.file_name().unwrap())).unwrap();
    }
    to
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// A USFM Bible kept as eBiblia keeps it (each book gzipped, a summary beside them) reads exactly as its plain files
/// did, from the summary without reading its books, and again by reading them when the summary no longer fits.
#[test]
fn a_compacted_usfm_bible_reads_as_its_plain_files() {
    use ebtext::usfm::Bible;
    let folder = sample_copy("same");
    let plain = Bible::open(&folder).unwrap();
    let plain_dumps = support::usfm_dumps(&folder);
    let shape = |b: &Bible| -> Vec<String> {
        b.books
            .iter()
            .map(|f| {
                let mut lasts: Vec<(u32, u32)> = f.last_verses.iter().map(|(c, v)| (*c, *v)).collect();
                lasts.sort();
                format!(
                    "{} {:?} {lasts:?} {:?} {:?} {:?}",
                    f.book.code, f.chapters, f.short_name, f.long_name, f.abbreviation
                )
            })
            .collect()
    };

    assert!(Bible::compact(&folder).unwrap(), "plain files: compacted");
    assert_eq!(
        names(&folder),
        [
            "00-FRTsample.usfm.gz",
            "01-GENsample.usfm.gz",
            "19-PSAsample.usfm.gz",
            "40-MATsample.SFM.gz",
            "ebiblia-books.txt",
            "notes.txt"
        ],
        "every book file gzipped, other files left, a summary"
    );
    assert!(!Bible::compact(&folder).unwrap(), "already compact: nothing to do");

    let compact = Bible::open(&folder).unwrap();
    assert_eq!(shape(&compact), shape(&plain));
    assert_eq!(compact.features(), plain.features());
    assert_eq!(compact.versification(None).name, plain.versification(None).name);
    assert_eq!(support::usfm_dumps(&folder), plain_dumps, "the same reading, chapter by chapter");

    // the summary is what opens it: a book in it opens though its file was not read
    let summary = std::fs::read_to_string(folder.join("ebiblia-books.txt")).unwrap();
    std::fs::write(folder.join("ebiblia-books.txt"), summary.replace("\tGenesis\t", "\tFrom the summary\t")).unwrap();
    assert!(shape(&Bible::open(&folder).unwrap()).iter().any(|s| s.contains("From the summary")));

    // a file the summary does not name (added, or changed in size): the books are read
    std::fs::write(folder.join("ebiblia-books.txt"), &summary).unwrap();
    std::fs::copy(folder.join("01-GENsample.usfm.gz"), folder.join("99-extra.usfm.gz")).unwrap();
    let reread = Bible::open(&folder).unwrap();
    assert_eq!(shape(&reread), shape(&plain), "a second Genesis is not kept (the first of each code is)");
    std::fs::remove_file(folder.join("99-extra.usfm.gz")).unwrap();
    std::fs::remove_dir_all(folder).unwrap();
}

/// The books of the Syriac and Ethiopian Bibles open, in their order, and are read by code; a summary written before eBiblia
/// knew them, which leaves them out, is not used.
#[test]
fn every_usfm_book_opens() {
    use ebtext::usfm::Bible;
    use ebversification::{verses_in, ENGLISH};
    let folder = sample_copy("every");
    let added = ["4BA", "REP", "3MQ", "2MQ", "1MQ", "LBA", "2BA", "PS3"];
    for code in added {
        std::fs::write(folder.join(format!("{code}.usfm")), format!("\\id {code}\n\\c 1\n\\p\n\\v 1 One.\n\\v 2 Two."))
            .unwrap();
    }
    let check = || {
        let bible = Bible::open(&folder).unwrap();
        let codes: Vec<&str> = bible.books.iter().map(|b| b.book.code).filter(|c| added.contains(c)).collect();
        assert_eq!(codes, ["PS3", "2BA", "LBA", "1MQ", "2MQ", "3MQ", "REP", "4BA"]);
        let books = bible.work_books();
        for code in added {
            let read = verses_in(&format!("{code} 1:2"), &books, None, &ENGLISH);
            assert_eq!(read.iter().map(|v| (books[v.book].own_names[0], v.verse)).collect::<Vec<_>>(), [(code, 2)]);
        }
    };
    check();
    assert!(Bible::compact(&folder).unwrap());
    check();
    let path = folder.join("ebiblia-books.txt");
    let summary = std::fs::read_to_string(&path).unwrap();
    let older =
        summary.lines().filter(|l| !(l.starts_with("book\t") && added.iter().any(|c| l.contains(&format!("\t{c}\t")))));
    let older = older.collect::<Vec<_>>().join("\n").replace("ebiblia-books 2", "ebiblia-books 1");
    std::fs::write(&path, older).unwrap();
    check();
    std::fs::remove_dir_all(folder).unwrap();
}

/// A Bible's books are in the order of its files' numbers; with a file that has none, in Paratext's.
#[test]
fn books_are_in_the_files_order() {
    use ebtext::usfm::Bible;
    let order = |names: &[(&str, &str)]| -> String {
        let folder = std::env::temp_dir().join(format!("ebtext-order-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        for (name, code) in names {
            std::fs::write(folder.join(name), format!("\\id {code}\n\\c 1\n\\p\n\\v 1 One.")).unwrap();
        }
        let codes = || Bible::open(&folder).unwrap().books.iter().map(|b| b.book.code).collect::<Vec<_>>().join(" ");
        let plain = codes();
        assert!(Bible::compact(&folder).unwrap());
        assert_eq!(codes(), plain, "from the summary");
        assert_eq!(Bible::open(&folder).unwrap().work_books().len(), names.len());
        std::fs::remove_dir_all(&folder).unwrap();
        plain
    };
    // eBible's: the deuterocanon between the testaments
    assert_eq!(order(&[("70-MATx.usfm", "MAT"), ("41-TOBx.usfm", "TOB"), ("40-MALx.usfm", "MAL")]), "MAL TOB MAT");
    // a printed Catholic order
    assert_eq!(order(&[("17-TOB.usfm", "TOB"), ("16-NEH.usfm", "NEH"), ("22-JOB.usfm", "JOB")]), "NEH TOB JOB");
    // the number is what comes before the code, which may begin with one
    let paratext =
        [("08RUT.SFM", "RUT"), ("091SA.SFM", "1SA"), ("102SA.SFM", "2SA"), ("111KI.SFM", "1KI"), ("67REV.SFM", "REV")];
    assert_eq!(order(&paratext), "RUT 1SA 2SA 1KI REV");
    assert_eq!(order(&[("A4EZA.SFM", "EZA"), ("87PSS.SFM", "PSS"), ("C3LAO.SFM", "LAO")]), "PSS EZA LAO");
    // no numbers, or one without
    assert_eq!(order(&[("1CH.usfm", "1CH"), ("GEN.usfm", "GEN"), ("2JN.usfm", "2JN")]), "GEN 1CH 2JN");
    assert_eq!(order(&[("02-MAT.usfm", "MAT"), ("03-GEN.usfm", "GEN"), ("TOB.usfm", "TOB")]), "GEN MAT TOB");
}

/// A Bible opened before its books were gzipped still reads them: a book's file is found in its other form.
#[test]
fn a_book_is_read_in_either_form() {
    use ebtext::usfm::Bible;
    let folder = sample_copy("either");
    let opened = Bible::open(&folder).unwrap();
    let genesis = opened.books.iter().find(|f| f.book.code == "GEN").unwrap();
    let before = opened.book(genesis).unwrap().chapter(1).unwrap().full.text;
    Bible::compact(&folder).unwrap();
    assert!(!genesis.path.exists(), "the plain file is gone");
    assert_eq!(opened.book(genesis).unwrap().chapter(1).unwrap().full.text, before);
    std::fs::remove_dir_all(folder).unwrap();
}

/// A chapter marked but with no verses (as in eBible.org's partial translations) keeps its place in the book's chapters
/// and has no last verse, from the summary as from the book.
#[test]
fn a_chapter_without_verses_reads_the_same_from_the_summary() {
    use ebtext::usfm::Bible;
    let folder = std::env::temp_dir().join(format!("ebtext-compact-{}-empty", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("02-GENpart.usfm"),
        "\\id GEN\n\\c 1\n\\p\n\\v 1 One.\n\\c 2\n\\c 3\n\\p\n\\v 1 Three.\n",
    )
    .unwrap();
    let lasts = |b: &Bible| {
        let mut l: Vec<(u32, u32)> = b.books[0].last_verses.iter().map(|(c, v)| (*c, *v)).collect();
        l.sort();
        (b.books[0].chapters.clone(), l)
    };
    let plain = lasts(&Bible::open(&folder).unwrap());
    assert_eq!(plain, (vec![1, 2, 3], vec![(1, 1), (3, 1)]));
    Bible::compact(&folder).unwrap();
    assert_eq!(lasts(&Bible::open(&folder).unwrap()), plain);
    std::fs::remove_dir_all(folder).unwrap();
}
