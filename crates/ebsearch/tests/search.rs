// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The index built from fixtures and searched as the apps search: ebsword's KJV fixture (Genesis 1–2, Psalm 117, John 3,
//! with Strong's numbers; read by ebsword, a dev-dependency, as the apps' native layer will) and
//! ebtext's USFM sample (a psalm's title).

use ebsearch::{index_usfm, marks, BookRef, Hit, IndexBuilder, Range, Search, SearchIndex, Words};
use ebsword::VerseModule;
use ebtext::VerseText;
use ebtext::{parse_chapter, ModuleFacts, ParsedText, Presentation, SourceType};
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ebiblia-search-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn kjv_index(name: &str) -> (SearchIndex, PathBuf) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ebsword/tests/fixtures");
    let mut module = VerseModule::open(&root, &root.join("mods.d/kjvzip.conf")).unwrap();
    let facts = ModuleFacts { source_type: SourceType::Osis, osis_q_to_tick: true };
    let folder = scratch(name);
    let mut builder = IndexBuilder::create(&folder).unwrap();
    for (index, book) in module.system.books.iter().enumerate() {
        let reference = BookRef { index: index as u32, osis: book.osis.to_string(), new_testament: index >= 39 };
        for chapter in 1..=book.chapters() {
            let read = module.chapter_of(book, chapter).unwrap();
            let entries: Vec<(u32, &str)> = read
                .entries
                .iter()
                .map(|e| (e.verse as u32, &read.text[e.start as usize..(e.start + e.len) as usize]))
                .collect();
            if let Some(parsed) = parse_chapter(&entries, facts, false) {
                builder.add_chapter(&reference, chapter as u32, &parsed).unwrap();
            }
        }
    }
    (builder.finish().unwrap(), folder)
}

fn keys(hits: &[Hit]) -> Vec<String> {
    hits.iter()
        .map(|h| format!("{} {}:{}{}", h.osis, h.chapter, h.verse, if h.title { " title" } else { "" }))
        .collect()
}

#[test]
fn searches_as_the_apps_ask() {
    let (index, folder) = kjv_index("kjv-search");
    let find = |q: &str| keys(&index.search(&Search::new(q), &Range::All).unwrap());
    // a word, any case
    assert_eq!(find("beginning"), ["Gen 1:1"]);
    assert_eq!(find("BEGINNING"), ["Gen 1:1"]);
    // all words, any word, a phrase (the apps' three types)
    assert_eq!(find("God && world"), ["John 3:16", "John 3:17"]);
    assert_eq!(find("\"so loved the world\""), ["John 3:16"]);
    // a phrase's words in another order are not it, though John 3:16 has them all
    assert_eq!(find("\"world the loved so\""), Vec::<String>::new());
    assert_eq!(find("\"the world\" && loved"), ["John 3:16", "John 3:19"]);
    assert_eq!(find("\"God so loved\" || Nicodemus"), ["John 3:1", "John 3:4", "John 3:9", "John 3:16"]);
    assert_eq!(find("\"beginning the in\""), Vec::<String>::new());
    assert_eq!(find("Nicodemus || Eden"), ["Gen 2:8", "Gen 2:10", "Gen 2:15", "John 3:1", "John 3:4", "John 3:9"]);
    // fuzzy: a prefix
    assert!(find("Nicodem*").contains(&"John 3:1".to_string()));
    assert_eq!(find("Nicodem"), Vec::<String>::new());
    // Strong's: with and without the Hebrew zero, a bare number either language; typed with lemma: or chosen
    let loved = find("lemma:G25");
    assert!(loved.contains(&"John 3:16".to_string()), "{loved:?}");
    assert_eq!(find("lemma:H07225"), ["Gen 1:1"]);
    assert_eq!(find("lemma:H7225"), ["Gen 1:1"]);
    assert_eq!(find("lemma:7225"), ["Gen 1:1"]);
    assert_eq!(find("lemma:G7225"), Vec::<String>::new());
    let chosen = |search: Search| keys(&index.search(&search, &Range::All).unwrap());
    assert_eq!(chosen(Search { strongs: true, ..Search::new("G25") }), loved);
    assert_eq!(chosen(Search { strongs: true, ..Search::new("g25 world") }), ["John 3:16", "John 3:19"]);
    // what is typed, taken as chosen
    assert_eq!(chosen(Search::new("so loved world")), ["John 3:16"]);
    assert_eq!(chosen(Search { words: Words::Phrase, ..Search::new("so loved the world") }), ["John 3:16"]);
    assert_eq!(chosen(Search { words: Words::Any, ..Search::new("Nicodemus Eden") }), find("Nicodemus || Eden"));
    assert_eq!(chosen(Search { word_starts: true, ..Search::new("nicodem") }), find("Nicodemus"));
    // ranges
    let god_nt = keys(&index.search(&Search::new("God"), &Range::NewTestament).unwrap());
    assert!(!god_nt.is_empty() && god_nt.iter().all(|k| k.starts_with("John")));
    let god_ot = keys(&index.search(&Search::new("God"), &Range::OldTestament).unwrap());
    assert!(!god_ot.is_empty() && god_ot.iter().all(|k| k.starts_with("Gen") || k.starts_with("Ps")));
    assert_eq!(
        keys(&index.search(&Search::new("praise"), &Range::Book("Ps".into())).unwrap()),
        ["Ps 117:1", "Ps 117:2"]
    );
    // canonical order; nothing for nothing
    let all = find("the");
    assert_eq!(all.first().map(String::as_str), Some("Gen 1:1"));
    assert_eq!(all.last().map(String::as_str), Some("John 3:36"));
    assert_eq!(find(""), Vec::<String>::new());
    assert_eq!(find("\"\""), Vec::<String>::new());
    // opened again from its folder
    drop(index);
    let again = SearchIndex::open(&folder).unwrap().unwrap();
    assert_eq!(keys(&again.search(&Search::new("beginning"), &Range::All).unwrap()), ["Gen 1:1"]);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_psalm_title_is_found_as_a_title() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ebtext/tests/fixtures/usfm-sample");
    let folder = scratch("usfm");
    let mut progress = Vec::new();
    let index = index_usfm(&sample, &folder, |p| progress.push(p)).unwrap().unwrap();
    assert_eq!(progress.last(), Some(&1.0));
    assert_eq!(keys(&index.search(&Search::new("fled"), &Range::All).unwrap()), ["Ps 3:1 title"]);
    assert_eq!(keys(&index.search(&Search::new("David"), &Range::All).unwrap()), ["Ps 3:1 title"]);
    assert_eq!(keys(&index.search(&Search::new("lemma:H1732"), &Range::All).unwrap()), ["Ps 3:1 title"]);
    assert_eq!(keys(&index.search(&Search::new("director"), &Range::All).unwrap()), ["Ps 4:1 title"]);
    // a section heading is not indexed
    assert_eq!(keys(&index.search(&Search::new("heading"), &Range::All).unwrap()), Vec::<String>::new());
    assert_eq!(keys(&index.search(&Search::new("\"how many\""), &Range::All).unwrap()), ["Ps 3:1"]);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn an_old_format_is_built_again() {
    let folder = scratch("format");
    std::fs::create_dir_all(&folder).unwrap();
    assert!(SearchIndex::open(&folder).unwrap().is_none());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn did_you_mean() {
    let (index, folder) = kjv_index("kjv-suggest");
    // a word the index lacks: the closest it has, nearest first
    let s = index.suggestions(&Search::new("Nicodemas"), 3).unwrap();
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].word, "nicodemas");
    assert_eq!(s[0].candidates.first().map(String::as_str), Some("nicodemus"));
    assert_eq!(index.did_you_mean(&Search::new("Nicodemas && Jesus")).unwrap().as_deref(), Some("nicodemus && Jesus"));
    assert_eq!(
        index.did_you_mean(&Search::new("\"in the begining\"")).unwrap().as_deref(),
        Some("\"in the beginning\"")
    );
    assert_eq!(index.did_you_mean(&Search::new("beginnig || Edenn")).unwrap().as_deref(), Some("beginning || eden"));
    // nothing to suggest: every word is there, a Strong's number, a word's start, nothing close
    assert!(index.suggestions(&Search::new("Nicodemus"), 3).unwrap().is_empty());
    assert!(index.suggestions(&Search::new("lemma:G9999"), 3).unwrap().is_empty());
    let numbers = Search { strongs: true, ..Search::new("G9999") };
    assert!(index.suggestions(&numbers, 3).unwrap().is_empty());
    // the rest stays as it was typed, to be searched the same way
    let typed = Search { words: Words::Phrase, ..Search::new("In  the begining, GOD") };
    assert_eq!(index.did_you_mean(&typed).unwrap().as_deref(), Some("In  the beginning, GOD"));
    assert!(index.suggestions(&Search::new("Nicodemaz*"), 3).unwrap().is_empty());
    assert_eq!(index.did_you_mean(&Search::new("xyzzyq")).unwrap(), None);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn words_inside_text_written_without_spaces() {
    // Thai is written without spaces between words: the index keeps the runs between spaces, and a word is looked for
    // inside them. Text written for this test.
    let folder = scratch("thai");
    let mut builder = IndexBuilder::create(&folder).unwrap();
    let book = BookRef { index: 0, osis: "Gen".into(), new_testament: false };
    let verse = |verse: u32, text: &str| VerseText {
        verse,
        last_verse: None,
        title: false,
        text: text.into(),
        strongs: vec![],
    };
    builder
        .add_verses(&book, 1, &[verse(1, "พระเจ้ารักโลกนี้มาก ทุกคน"), verse(2, "โลกนี้สวยงาม"), verse(3, "love loved")])
        .unwrap();
    let index = builder.finish().unwrap();
    let find = |q: &str| keys(&index.search(&Search::new(q), &Range::All).unwrap());
    assert_eq!(find("รัก"), ["Gen 1:1"]); // "love", inside "พระเจ้ารักโลกนี้มาก"
    assert_eq!(find("โลกนี้"), ["Gen 1:1", "Gen 1:2"]); // "this world"
    assert_eq!(find("รัก && สวย"), Vec::<String>::new());
    assert_eq!(find("รัก || สวย"), ["Gen 1:1", "Gen 1:2"]);
    assert_eq!(find("ทุก"), ["Gen 1:1"]);
    // a script written with spaces is still matched by whole words
    assert_eq!(find("lov"), Vec::<String>::new());
    assert_eq!(find("love"), ["Gen 1:3"]);
    // and nothing is suggested for a word of such a script
    assert!(index.suggestions(&Search::new("ฟ้า"), 3).unwrap().is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}

/// What a search marks in a chapter shown with `options`: the marked parts of its text.
fn marked(parsed: &ParsedText, options: &Presentation, search: Search) -> Vec<String> {
    let text = parsed.present(options);
    marks(parsed, options, &search).into_iter().map(|(at, length)| text.substring(at, length).unwrap()).collect()
}

#[test]
fn marks_what_the_search_found() {
    let facts = ModuleFacts { source_type: SourceType::Osis, osis_q_to_tick: true };
    let entries = [
        (1, "<title>Of love</title><w lemma=\"strong:G26\">Love’s</w> belovèd<note>love</note> <w lemma=\"strong:G25\">loved</w> THE LORD."),
        (2, "The <w lemma=\"strong:G26\">love</w> of the <divineName>Lord</divineName>, the λόγος."),
    ];
    let parsed = parse_chapter(&entries, facts, false).unwrap();
    let plain = Presentation::default();
    let find = |text: &str| marked(&parsed, &plain, Search::new(text));
    // a word as the index has it: its possessive, not a longer word, a heading or a note
    assert_eq!(find("love"), ["Love’s", "love"]);
    assert_eq!(find("love's"), ["Love’s"], "an apostrophe as it is typed");
    assert_eq!(find("love*"), ["Love’s", "loved", "love"]);
    assert_eq!(find("beloved λογοσ"), ["belovèd", "λόγος"]);
    // a phrase where its words follow one another, across the verse's markup but not from verse to verse
    assert_eq!(find("\"the lord\""), ["THE LORD", "the LORD"]);
    assert_eq!(find("\"lord the love\""), Vec::<String>::new());
    assert_eq!(find("of && missing"), ["of"], "marked wherever they stand");
    assert_eq!(find("lemma:G26"), ["Love’s", "love"]);
    assert_eq!(marked(&parsed, &plain, Search { strongs: true, ..Search::new("26") }), ["Love’s", "love"]);
    assert_eq!(find(""), Vec::<String>::new());
    // with every marker shown, the words alone are marked: a marker among a phrase's words is not
    let shown = Presentation { strongs: true, verse_per_line: true, ..Presentation::default() };
    assert!(parsed.present(&shown).text.contains("26"));
    let words = marked(&parsed, &shown, Search::new("\"beloved loved\""));
    assert_eq!(words.concat(), "belovèd loved");
    assert_eq!(marked(&parsed, &shown, Search::new("26")), Vec::<String>::new());
    // Thai: the word inside the run, with its tone marks
    let thai = parse_chapter(&[(1, "พระเจ้ารักโลกนี้มาก")], facts, false).unwrap();
    assert_eq!(marked(&thai, &plain, Search::new("เจ้า")), ["เจ้า"]);
    assert_eq!(marked(&thai, &plain, Search::new("นี")), ["นี้"]);
}
