// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ScriptureViewer's fixtures: the texts its tests and its Android demo show, made by the library as the apps get them
//! (`eb_library_text`'s parse, presentation and identity) and written as the text's JSON (`ScriptureText::to_json`, which
//! `EbScriptureText(json:)` and `EbScriptureText.fromJson` read). Only public-domain text and our own: the KJV's Psalm 119
//! (ScriptureViewer's `TestModules/KJV`), a small invented chapter with one of everything, an invented USFM chapter and
//! the styler's snippets.
//!
//! usage: viewer_fixtures <ScriptureViewer folder>
//! Writes, in `Tests/ScriptureViewerTests/Fixtures` (which the Android demo and tests read too):
//!  - `chapter_basic.json`: the invented chapter, Strong's, morphology, notes and red letter shown;
//!  - `psalm119_default.json`, `psalm119_markers.json`: the KJV's Psalm 119 with headings; with headings, Strong's and
//!    morphology;
//!  - `psalm23_titles.json`, `lexical_words.json`, `lexical_two_words.json`: the iOS styler's other tests (`SNIPPETS`);
//!  - `usfm_roles.json`: an invented USFM chapter with USFM 3's roles, superscript, ruby and bold italic.

use ebsword::VerseModule;
use ebtext::{parse_chapter, ModuleFacts, PassageIdentity, Presentation, Profile, ScriptureText, SourceType};
use std::path::Path;

/// The invented chapter (ScriptureViewer's `ChapterFixture`): verse numbers, a Strong's marker, italic, a footnote, red
/// letter, a morphology marker, a character outside the Basic Multilingual Plane, a poetry line, nested bold and italic,
/// small text and a link. Our own text.
const BASIC: [(u32, &str); 5] = [
    (1, "In the beginning <w lemma=\"strong:H07225\">God</w> created the heaven and the earth."),
    (
        2,
        "And the earth was <transChange type=\"added\">without form</transChange>, and void;\u{00A0}darkness <note n=\"a\">A footnote.</note> was upon the deep.",
    ),
    (3, "<q who=\"Jesus\" marker=\"\"><w morph=\"robinson:HNC\">Let there be light</w></q> \u{05D1}"),
    (4, "<lg><l level=\"1\">Indented poetry line</l></lg>"),
    (
        5,
        "Second paragraph \u{1D50A} with <hi type=\"bold\">bold<hi type=\"italic\">both</hi></hi><hi type=\"italic\">italic</hi> repair, <hi type=\"small\">small print</hi>, and a <reference osisRef=\"John.3.16\">link</reference>.",
    ),
];

/// An invented USFM chapter (our own text): a heading of each level, the paragraphs and poetry USFM 3 tells apart, a list's
/// levels, superscript, ruby (with a named and a default gloss) and bold italic.
const USFM_ROLES: &str = "\\id GEN\n\\c 1\n\\ms1 Major\n\\s1 Section\n\\s2 Subsection\n\\s3 Third\n\\p\n\\v 1 Prose, the 1\\sup st\\sup* day.\n\
\\q1\n\\v 2 A line of poetry,\n\\q2 indented further,\n\\qc centred,\n\\m and prose goes on after it.\n\
\\pi1\n\\v 3 An indented paragraph with \\rb 漢|gloss=\"hàn\"\\rb* and \\rb 字|zì\\rb*.\n\\pc \\v 4 A centred inscription.\n\
\\pr \\v 5 A refrain on the right.\n\\li1 \\v 6 An item,\n\\li2 an item within it,\n\\li3 and one deeper.\n\
\\ph1 \\v 7 A hanging paragraph \\bdit both bold and italic\\bdit* that wraps under its own first line.\n";

/// The styler's other tests (our own text, and the KJV's first words of Psalm 23), the default presentation: a chapter's and
/// a psalm's titles; words with a Strong's number or a morphology code beside one with neither; two tagged words a space
/// apart.
const SNIPPETS: [(&str, &[(u32, &str)]); 3] = [
    (
        "psalm23_titles.json",
        &[
            (
                0,
                "<chapter osisID=\"Ps.23\" sID=\"c\"/><title type=\"chapter\">PSALM 23.</title><title type=\"psalm\" canonical=\"true\">A Psalm of David.</title>",
            ),
            (1, "The LORD is my shepherd."),
        ],
    ),
    (
        "lexical_words.json",
        &[(1, "In the <w lemma=\"strong:H7225\">beginning</w> God <w morph=\"robinson:N-NSF\">created</w>.")],
    ),
    (
        "lexical_two_words.json",
        &[(1, "In the <w lemma=\"strong:H7225\">beginning</w> <w lemma=\"strong:H430\">God</w>.")],
    ),
];

fn write(out: &Path, name: &str, text: &ScriptureText) {
    let json = text.to_json();
    assert_eq!(&ScriptureText::from_json(&json).expect("reads"), text, "{name} round trip");
    std::fs::write(out.join(name), json + "\n").expect("written");
    println!("{name}: {} UTF-16 units, {} spans", text.text.encode_utf16().count(), text.spans.len());
}

/// A chapter of a SWORD module in the test modules, parsed and presented as `eb_library_text` does.
fn module_chapter(
    viewer: &Path,
    folder: &str,
    conf: &str,
    book: &str,
    chapter: u32,
    shown: &Presentation,
) -> ScriptureText {
    let root = viewer.join("TestModules").join(folder);
    let mut module = VerseModule::open(&root, &root.join("mods.d").join(conf)).expect("module");
    let conf = &module.conf;
    let facts = ModuleFacts {
        source_type: SourceType::from_conf(conf.get("SourceType")),
        osis_q_to_tick: conf.get("OSISqToTick").is_none_or(|v| !v.trim().eq_ignore_ascii_case("false")),
    };
    let commentary = conf.get("ModDrv").is_some_and(|d| d.to_lowercase().contains("com"));
    let (name, versification) = (conf.name.clone(), conf.get("Versification").unwrap_or("KJV").to_string());
    let read = module.chapter(book, chapter as usize).expect("chapter");
    let raw: Vec<(u32, &str)> = read
        .entries
        .iter()
        .map(|e| (e.verse as u32, &read.text[e.start as usize..(e.start + e.len) as usize]))
        .collect();
    let mut text = parse_chapter(&raw, facts, commentary).expect("parsed").present(shown);
    text.identity = Some(PassageIdentity { work: name, versification, book: book.to_string(), chapter: Some(chapter) });
    text
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        eprintln!("usage: viewer_fixtures <ScriptureViewer folder>");
        std::process::exit(2);
    }
    let viewer = Path::new(&args[1]);
    let out = viewer.join("Tests/ScriptureViewerTests/Fixtures");

    let all_markers = Presentation { strongs: true, morphology: true, ..Presentation::default() };
    let osis = |entries: &[(u32, &str)]| {
        ebtext::osis::parse_chapter(entries, ebtext::OsisOptions::default(), Profile::Chapter)
    };
    write(&out, "chapter_basic.json", &osis(&BASIC).present(&all_markers));
    for (name, entries) in SNIPPETS {
        write(&out, name, &osis(entries).present(&Presentation::default()));
    }
    write(&out, "usfm_roles.json", &ebtext::usfm::parse(USFM_ROLES).present(&Presentation::default()));

    // ScriptureViewer's Psalm 119 variants: only these shown
    let none = Presentation {
        headings: false,
        footnotes: false,
        cross_references: false,
        red_letter: false,
        ..Presentation::default()
    };
    for (name, shown) in [
        ("psalm119_default.json", Presentation { headings: true, ..none }),
        ("psalm119_markers.json", Presentation { headings: true, strongs: true, morphology: true, ..none }),
    ] {
        write(&out, name, &module_chapter(viewer, "KJV", "kjv.conf", "Ps", 119, &shown));
    }
}
