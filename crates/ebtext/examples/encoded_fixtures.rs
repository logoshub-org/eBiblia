// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! ScriptureViewer's encoded fixtures: the texts its tests, its demo and its Android tests show, made by
//! the library as the apps get them (`eb_library_text`'s parse, presentation and identity) and written as encoded text. Only
//! public-domain text and our own: the KJV's Psalm 119 and John 3 (ScriptureViewer's `TestModules`: the KJV module, and
//! eBible.org's KJV 2006 in USFM), the Fourfold Gospel's Matthew 1 (a GBF commentary, `TestModules/TFG`), and a small
//! invented chapter with one of everything (the iOS viewer's tests).
//!
//! usage: encoded_fixtures <ScriptureViewer folder>
//! Writes, in the iOS viewer's test fixtures (`Tests/ScriptureViewerTests/Fixtures`) the styler's, and in the Kotlin parity
//! tests' resources (`Transpile/Tests/ScriptureTextTests/Resources`, which the Android demo and tests read too) the rest:
//!  - `chapter_basic.ebtx` (in both): the invented chapter, Strong's, morphology, notes and red letter shown;
//!  - `psalm119_default.ebtx`, `psalm119_markers.ebtx`, `psalm119_lines.ebtx`: the KJV's Psalm 119 with headings; with
//!    headings, Strong's and morphology; one verse a line with cross references (the options of ScriptureViewer's own
//!    Psalm 119 tests, whose expected digests the decoded fixtures must still give);
//!  - `tfg_matt1.ebtx`: the Fourfold Gospel's Matthew 1, the default presentation;
//!  - `usfm_kjv_john3.ebtx`: John 3 from the KJV 2006 USFM Bible, every option on;
//!  - `psalm23_titles.ebtx`, `lexical_words.ebtx`, `lexical_two_words.ebtx`: the iOS styler's other tests (`SNIPPETS`);
//!  - `usfm_roles.ebtx` (in both): an invented USFM chapter with USFM 3's roles, superscript, ruby and bold italic.

use ebsword::VerseModule;
use ebtext::{encoded, parse_chapter, ModuleFacts, PassageIdentity, Presentation, Profile, ScriptureText, SourceType};
use std::path::{Path, PathBuf};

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
        "psalm23_titles.ebtx",
        &[
            (
                0,
                "<chapter osisID=\"Ps.23\" sID=\"c\"/><title type=\"chapter\">PSALM 23.</title><title type=\"psalm\" canonical=\"true\">A Psalm of David.</title>",
            ),
            (1, "The LORD is my shepherd."),
        ],
    ),
    (
        "lexical_words.ebtx",
        &[(1, "In the <w lemma=\"strong:H7225\">beginning</w> God <w morph=\"robinson:N-NSF\">created</w>.")],
    ),
    (
        "lexical_two_words.ebtx",
        &[(1, "In the <w lemma=\"strong:H7225\">beginning</w> <w lemma=\"strong:H430\">God</w>.")],
    ),
];

fn write(out: &Path, name: &str, text: &ScriptureText) {
    let bytes = encoded::encode(text);
    assert_eq!(&encoded::decode(&bytes).expect("decodes"), text, "{name} round trip");
    std::fs::write(out.join(name), bytes).expect("written");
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
        eprintln!("usage: encoded_fixtures <ScriptureViewer folder>");
        std::process::exit(2);
    }
    let viewer = PathBuf::from(&args[1]);
    let ios = viewer.join("Tests/ScriptureViewerTests/Fixtures");
    let out = viewer.join("Transpile/Tests/ScriptureTextTests/Resources");
    std::fs::create_dir_all(&out).expect("out folder");

    let all_markers = Presentation { strongs: true, morphology: true, ..Presentation::default() };
    let osis = |entries: &[(u32, &str)]| {
        ebtext::osis::parse_chapter(entries, ebtext::OsisOptions::default(), Profile::Chapter)
    };
    write(&ios, "chapter_basic.ebtx", &osis(&BASIC).present(&all_markers));
    write(&out, "chapter_basic.ebtx", &osis(&BASIC).present(&all_markers));
    for (name, entries) in SNIPPETS {
        write(&ios, name, &osis(entries).present(&Presentation::default()));
    }
    let roles = ebtext::usfm::parse(USFM_ROLES).present(&Presentation::default());
    write(&ios, "usfm_roles.ebtx", &roles);
    write(&out, "usfm_roles.ebtx", &roles);

    // ScriptureViewer's Psalm 119 variants: ScriptureDisplayOptions with only these on
    let none = Presentation {
        headings: false,
        footnotes: false,
        cross_references: false,
        red_letter: false,
        ..Presentation::default()
    };
    for (name, shown) in [
        ("psalm119_default.ebtx", Presentation { headings: true, ..none }),
        ("psalm119_markers.ebtx", Presentation { headings: true, strongs: true, morphology: true, ..none }),
        ("psalm119_lines.ebtx", Presentation { verse_per_line: true, cross_references: true, ..none }),
    ] {
        write(&out, name, &module_chapter(&viewer, "KJV", "kjv.conf", "Ps", 119, &shown));
    }
    write(&out, "tfg_matt1.ebtx", &module_chapter(&viewer, "TFG", "tfg.conf", "Matt", 1, &Presentation::default()));

    let folder = viewer.join("TestModules/USFM/eng-kjv2006");
    let bible = ebtext::usfm::Bible::open(&folder).expect("USFM Bible");
    let file = bible.books.iter().find(|f| f.book.osis == "John").expect("John");
    let every = Presentation { verse_per_line: true, ..all_markers };
    let mut john = bible.book(file).and_then(|b| b.chapter(3)).expect("John 3").present(&every);
    let (versification, _) = bible.versification(None);
    john.identity = Some(PassageIdentity {
        work: "eng-kjv2006".into(),
        versification: versification.name.clone(),
        book: "John".into(),
        chapter: Some(3),
    });
    write(&out, "usfm_kjv_john3.ebtx", &john);
}
