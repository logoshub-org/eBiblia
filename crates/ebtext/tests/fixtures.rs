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
    assert_eq!(compact.versification(None), plain.versification(None));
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
