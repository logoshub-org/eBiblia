// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The text's rules (`tap`, `copying`, `highlight`, `validation`, `json`, `style`, `detail` and the model's own): the cases
//! of ScriptureViewer 0.6.0's tests of them (`Tests/ScriptureTextTests` and `Transpile/Tests`), ported, and every text of
//! ebtext's fixtures held to them. The corpus test holds every text of the corpus to the Swift's own answers
//! (`tests/corpus.rs`, `tests/support/rules.rs`).

mod support;

use ebtext::model::is_ordered;
use ebtext::style::DEFAULT_SUPERSCRIPT;
use ebtext::tap::kind;
use ebtext::{
    encoded, parse_chapter, Alignment, Attribute, Block, DetailContent, DetailSection, Highlight, HighlightStyle,
    HighlightTarget, Language, LexicalData, MorphologyCode, Note, NoteKind, ParagraphRole, PassageIdentity,
    Presentation, ResolvedHighlight, Scheme, ScriptureText, Span, StrongsNumber, StyleSheet, TapTarget, TextTransforms,
    VerseRange, WordAnchor, WordReference,
};
use serde_json::Value;
use std::path::Path;
use support::RawModule;

fn span(start: usize, length: usize, attribute: Attribute) -> Span {
    Span { start, length, attribute }
}

fn verse(verse: u32, start: usize, length: usize) -> VerseRange {
    VerseRange::new(verse, start, length, None, None)
}

fn word(verse: u32, index: usize, start: usize, length: usize) -> WordAnchor {
    WordAnchor { verse, index, start, length }
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

fn strongs(token: &str) -> StrongsNumber {
    StrongsNumber::parse(token).unwrap()
}

fn lexical(lemma: Option<&str>, morph: Option<&str>) -> LexicalData {
    LexicalData::parse(lemma, morph)
}

fn text(s: &str, spans: Vec<Span>, verses: Vec<VerseRange>) -> ScriptureText {
    ScriptureText::new(s.to_string(), spans, verses, Vec::new(), Vec::new())
}

fn note(id: &str, text: &str, references: &[&str], kind: NoteKind) -> Note {
    Note { id: id.into(), text: text.into(), references: references.iter().map(|r| r.to_string()).collect(), kind }
}

fn substring(t: &ScriptureText, start: usize, length: usize) -> String {
    t.substring(start, length).unwrap()
}

// Copying (CopyTextTests)

/// "1In the beginning<07225> God⁠n created.\n2And the earth." with a verse number, a Strong's marker, a word joiner and
/// a footnote's letter, as the OSIS parser lays them out.
fn copy_model() -> ScriptureText {
    let first = "1In the beginning<07225> God\u{2060}n created.";
    let second = "2And the earth.";
    let marker = units("1In the beginning");
    let note_at = units("1In the beginning<07225> God\u{2060}");
    let second_start = units(first) + 1;
    text(
        &format!("{first}\n{second}"),
        vec![
            span(0, 1, Attribute::VerseNumber(1)),
            span(marker, units("<07225>"), Attribute::Strongs(strongs("strong:H07225"))),
            span(note_at, 1, Attribute::Footnote("1.1".into())),
            span(second_start, 1, Attribute::VerseNumber(2)),
        ],
        vec![verse(1, 0, units(first)), verse(2, second_start, units(second))],
    )
}

#[test]
fn a_verse_copies_as_its_words_with_its_number_apart() {
    let copied = copy_model().copied_verse(1).unwrap();
    assert_eq!(copied.text, "1 In the beginning God created.");
    assert_eq!(copied.verses, Some(1..=1));
}

#[test]
fn a_selection_across_verses_keeps_both_numbers_and_says_which_verses() {
    let m = copy_model();
    let copied = m.copied_range(0, m.utf16_length() as i64);
    assert_eq!(copied.text, "1 In the beginning God created.\n2 And the earth.");
    assert_eq!(copied.verses, Some(1..=2));
    assert!(copied.takes_in_verse_number);
}

#[test]
fn a_selection_takes_in_a_verse_number_only_when_it_reaches_one() {
    let m = copy_model();
    let second = m.verses[1].start as i64;
    assert!(!m.copied_range(2, 5).takes_in_verse_number, "words of verse 1");
    assert!(m.copied_range(0, 3).takes_in_verse_number, "from verse 1's number");
    assert!(m.copied_range(second - 4, 6).takes_in_verse_number, "across verse 2's number");
    assert!(!m.copied_range(second + 1, 3).takes_in_verse_number, "words of verse 2");
    assert!(m.copied_verse(2).unwrap().takes_in_verse_number, "a whole verse");
}

#[test]
fn a_selection_inside_a_verse_has_no_number_and_no_joiner() {
    let m = copy_model();
    let copied = m.copied_range(units("1In the beginning<07225> ") as i64, units("God\u{2060}n created") as i64);
    assert_eq!(copied.text, "God created");
    assert!(!copied.text.contains('\u{2060}'));
    assert_eq!(copied.verses, Some(1..=1));
}

#[test]
fn text_with_no_verses_has_no_verse_range() {
    let entry = text("agape: love", vec![], vec![]);
    let copied = entry.copied_range(0, 11);
    assert_eq!((copied.text.as_str(), copied.verses, copied.takes_in_verse_number), ("agape: love", None, false));
    assert_eq!(entry.copied_range(50, 5).text, "");
    assert_eq!(entry.copied_verse(1), None);
}

/// A character outside the Basic Multilingual Plane is two UTF-16 units: copying keeps the pair together. Gothic (𐌰𐌹𐍅), a
/// CJK Extension B ideograph (𠀀) and a mathematical letter (𝔄) are real cases.
#[test]
fn characters_outside_the_basic_plane_copy_whole() {
    let words = "𐌰𐌹𐍅 𠀀 𝔄";
    let s = format!("1{words}");
    let m = text(&s, vec![span(0, 1, Attribute::VerseNumber(1))], vec![verse(1, 0, units(&s))]);
    let copied = m.copied_verse(1).unwrap();
    assert_eq!(copied.text, format!("1 {words}"));
    assert!(!copied.text.contains('\u{FFFD}'));
    let start = units("1𐌰") as i64;
    assert_eq!(m.copied_range(start, units(&s) as i64 - start).text, "𐌹𐍅 𠀀 𝔄");
}

#[test]
fn ranges_outside_the_text_are_clipped() {
    let m = copy_model();
    assert_eq!(m.copied_range(-5, 7).text, "1 I");
    assert_eq!(m.copied_range(-5, 3).text, "");
    assert_eq!(m.copied_range(5, 0).text, "");
    assert_eq!(m.copied_range(5, -3).text, "");
    assert_eq!(m.copied_range(i64::MAX, i64::MAX).text, "");
    let n = m.utf16_length() as i64;
    assert_eq!(m.copied_range(n - 3, 10).text, "th.");
}

// Headings (HeadingTests, and VerseBridgeTests' heading)

#[test]
fn the_heading_goes_on_its_own_line_and_everything_else_moves_down() {
    let entry = text("the article", vec![span(4, 7, Attribute::Italic)], vec![verse(1, 0, 11)]);
    let headed = entry.prepending_heading("3588 – ὁ", ParagraphRole::S1);
    assert_eq!(headed.text, "3588 – ὁ\nthe article");
    assert_eq!(headed.spans.first(), Some(&span(0, 8, Attribute::Block(ParagraphRole::S1))));
    assert_eq!(headed.spans.last(), Some(&span(13, 7, Attribute::Italic)));
    assert_eq!(substring(&headed, 13, 7), "article");
    assert_eq!(headed.verses, [verse(1, 9, 11)]);
}

#[test]
fn an_empty_heading_changes_nothing() {
    let entry = text("x", vec![], vec![]);
    assert_eq!(entry.prepending_heading("  ", ParagraphRole::S1), entry);
    assert_eq!(entry.prepending_heading(" \n\t\r ", ParagraphRole::S1), entry);
}

#[test]
fn a_heading_is_trimmed_and_keeps_its_role_and_the_identity() {
    let mut entry = text("x", vec![], vec![]);
    entry.identity =
        Some(PassageIdentity { work: "W".into(), versification: "KJV".into(), book: "Gen".into(), chapter: None });
    let headed = entry.prepending_heading("\t Title \n", ParagraphRole::Mt1);
    assert_eq!(headed.text, "Title\nx");
    assert_eq!(headed.spans, [span(0, 5, Attribute::Block(ParagraphRole::Mt1))]);
    assert_eq!(headed.identity, entry.identity);
}

// Highlights (HighlightTests)

/// "1In the beginning<H430> God\n2And the Earth", markers over the numbers and the Strong's number.
fn highlight_sample() -> ScriptureText {
    let s = "1In the beginning<H430> God\n2And the Earth";
    let second = units(s) - units("2And the Earth");
    text(
        s,
        vec![
            span(0, 1, Attribute::VerseNumber(1)),
            span(17, 6, Attribute::Strongs(strongs("strong:H0430"))),
            span(second, 1, Attribute::VerseNumber(2)),
        ],
        vec![verse(1, 0, second - 1), verse(2, second, 14)],
    )
}

fn highlight(target: HighlightTarget, style: HighlightStyle) -> Highlight {
    Highlight { target, style }
}

#[test]
fn a_verse_highlight_takes_in_its_number() {
    let m = highlight_sample();
    let resolved = m.resolve(&[highlight(HighlightTarget::Verse(1), HighlightStyle::bookmark(Some("#FF0000")))]);
    assert_eq!(resolved.len(), 1);
    assert_eq!(substring(&m, resolved[0].start, resolved[0].length), "1In the beginning<H430> God");
    assert_eq!(resolved[0].style, HighlightStyle::bookmark(Some("#FF0000")));
    let second = m.resolve(&[highlight(HighlightTarget::Verse(2), HighlightStyle::search())]);
    assert_eq!(substring(&m, second[0].start, second[0].length), "2And the Earth");
}

#[test]
fn a_missing_verse_or_an_out_of_range_range_is_ignored() {
    let m = highlight_sample();
    let range = |start, length| highlight(HighlightTarget::Range { start, length }, HighlightStyle::search());
    assert!(m
        .resolve(&[highlight(HighlightTarget::Verse(9), HighlightStyle::search()), range(100, 5), range(-1, 2)])
        .is_empty());
    assert!(m.resolve(&[range(0, 0), range(3, -1), range(i64::MAX, 2)]).is_empty());
    assert_eq!(m.resolve(&[range(1, 2)]).first().map(|r| r.length), Some(2));
}

// Verse bridges (VerseBridgeTests)

/// "1-2 In the beginning\n3 And the earth": verses 1 and 2 bridged, then verse 3.
fn bridge_sample() -> ScriptureText {
    let s = "1-2 In the beginning\n3 And the earth";
    let third = units(s) - units("3 And the earth");
    text(
        s,
        vec![span(0, 3, Attribute::VerseNumber(1)), span(third, 1, Attribute::VerseNumber(3))],
        vec![VerseRange::new(1, 0, third - 1, Some(2), None), verse(3, third, 15)],
    )
}

#[test]
fn a_range_knows_its_verses_and_number() {
    let bridge = VerseRange::new(1, 0, 10, Some(2), None);
    assert_eq!(bridge.end_verse(), 2);
    assert!(bridge.contains(1) && bridge.contains(2) && !bridge.contains(3));
    assert_eq!(bridge.display_number(), "1-2");
    let single = verse(5, 0, 10);
    assert!(single.last_verse.is_none() && single.end_verse() == 5 && single.display_number() == "5");
    assert_eq!(VerseRange::new(5, 0, 1, Some(5), None).last_verse, None, "not a bridge");
    assert_eq!(VerseRange::new(5, 0, 1, Some(3), None).last_verse, None, "a backwards bridge is ignored");
    assert_eq!(VerseRange::new(3, 0, 1, None, Some("3a".into())).display_number(), "3a");
    assert_eq!(VerseRange::new(1, 0, 1, Some(2), Some("1–2".into())).display_number(), "1–2");
}

#[test]
fn any_verse_of_a_bridge_finds_the_bridge() {
    let m = bridge_sample();
    assert_eq!(m.verse_range_containing(1).map(|r| r.verse), Some(1));
    assert_eq!(m.verse_range_containing(2).map(|r| r.verse), Some(1));
    assert_eq!(m.verse_range_containing(3).map(|r| r.verse), Some(3));
    assert_eq!(m.verse_range_containing(4), None);
}

#[test]
fn highlighting_a_verse_of_a_bridge_highlights_the_bridge_with_its_number() {
    let m = bridge_sample();
    let resolved = m.resolve(&[highlight(HighlightTarget::Verse(2), HighlightStyle::bookmark(Some("#FF0000")))]);
    assert_eq!(resolved.len(), 1);
    assert_eq!(substring(&m, resolved[0].start, resolved[0].length), "1-2 In the beginning");
}

#[test]
fn copying_a_bridge_reports_all_its_verses() {
    let m = bridge_sample();
    let verse = m.copied_verse(2).unwrap();
    assert_eq!(verse.text, "1-2 In the beginning");
    assert_eq!(verse.verses, Some(1..=2));
    assert_eq!(m.copied_range(0, m.utf16_length() as i64).verses, Some(1..=3));
    assert_eq!(m.copied_range(4, 5).verses, Some(1..=2), "part of a bridge is still the bridge");
}

#[test]
fn a_heading_above_keeps_the_bridge() {
    let headed = bridge_sample().prepending_heading("Creation", ParagraphRole::S1);
    assert_eq!(headed.verses[0].last_verse, Some(2));
    assert_eq!(headed.verses[0].start, units("Creation\n"));
    let labelled = text("3a x", vec![], vec![VerseRange::new(3, 0, 4, None, Some("3a".into()))])
        .prepending_heading("H", ParagraphRole::S1);
    assert_eq!(labelled.verses[0].label.as_deref(), Some("3a"));
}

#[test]
fn ranges_saved_before_bridges_still_read() {
    let old =
        ScriptureText::from_json(r#"{"text": "x", "verses": [{"verse": 4, "start": 10, "length": 20}]}"#).unwrap();
    assert_eq!(old.verses, [verse(4, 10, 20)]);
    let mut bridged = text("x", vec![], vec![VerseRange::new(1, 0, 5, Some(2), Some("1–2".into()))]);
    bridged.identity = None;
    assert_eq!(ScriptureText::from_json(&bridged.to_json()).unwrap(), bridged);
}

// Taps (TapTargetTests)

fn passage() -> PassageIdentity {
    PassageIdentity { work: "KJV".into(), versification: "KJV".into(), book: "Ps".into(), chapter: Some(7) }
}

/// "1In the beginning<H430> God (T-NSF) n" with spans laid over it by hand.
fn tap_model(spans: Vec<Span>, notes: Vec<Note>) -> ScriptureText {
    let mut t = ScriptureText::new(
        "1In the beginning<H430> God (T-NSF) n".into(),
        spans,
        vec![verse(1, 0, 37)],
        notes,
        vec![word(1, 0, 1, 2), word(1, 1, 4, 3)],
    );
    t.identity = Some(passage());
    t
}

#[test]
fn plain_text_has_no_target() {
    let m = tap_model(vec![], vec![]);
    assert_eq!(m.tap_target(8), None);
    assert_eq!(m.tap_target(500), None);
}

#[test]
fn a_strongs_number_is_the_key_and_the_context_says_where() {
    let m = tap_model(vec![span(18, 6, Attribute::Strongs(strongs("strong:H0430")))], vec![]);
    let t = m.tap_target(20).unwrap();
    assert_eq!(t.kind, kind::STRONGS);
    assert_eq!(t.key, "H430");
    assert_eq!(t.strongs, Some(StrongsNumber { language: Some(Language::Hebrew), number: 430, suffix: None }));
    assert_eq!(t.attributes["language"], "Hebrew");
    assert_eq!(t.context.verse, Some(1));
    assert_eq!(t.context.offset, 20);
    assert_eq!(t.context.passage, Some(passage()));
}

#[test]
fn morph_keeps_its_scheme() {
    let code = MorphologyCode::parse("robinson:T-NSF").unwrap();
    let t = tap_model(vec![span(25, 8, Attribute::Morph(code.clone()))], vec![]).tap_target(26).unwrap();
    assert!(t.kind == kind::MORPH && t.key == "robinson:T-NSF");
    assert!(t.attributes["code"] == "T-NSF" && t.attributes["scheme"] == "robinson");
    assert_eq!(t.morphology, Some(MorphologyCode::new(Scheme::Robinson, "T-NSF".into(), None)));
}

#[test]
fn a_footnote_is_looked_up_in_the_texts_notes() {
    let notes = vec![
        note("1.1", "or, creeping", &[], NoteKind::Footnote),
        note("1.2", "see", &["Exod.25.5"], NoteKind::CrossReference),
    ];
    let m = tap_model(vec![span(36, 1, Attribute::Footnote("1.2".into()))], notes);
    let t = m.tap_target(36).unwrap();
    assert_eq!(t.kind, kind::CROSS_REFERENCE);
    assert_eq!(t.key, "1.2");
    assert_eq!(t.attributes["references"], "Exod.25.5");
    assert_eq!(t.attributes["text"], "see");
}

#[test]
fn a_footnote_target_carries_the_notes_text() {
    let m = ScriptureText::new(
        "word n".into(),
        vec![span(5, 1, Attribute::Footnote("1.1".into()))],
        vec![],
        vec![note("1.1", "or, creeping", &[], NoteKind::Footnote)],
        vec![],
    );
    let t = m.tap_target(5).unwrap();
    assert_eq!((t.kind.as_str(), t.attributes["text"].as_str()), (kind::FOOTNOTE, "or, creeping"));
    assert!(!t.attributes.contains_key("references"));
    // a footnote with no note is still a footnote, with nothing else to say
    let lost = text("word n", vec![span(5, 1, Attribute::Footnote("9".into()))], vec![]).tap_target(5).unwrap();
    assert!(lost.kind == kind::FOOTNOTE && lost.key == "9" && lost.attributes.is_empty());
}

fn link_target(link: &str) -> TapTarget {
    text("ref", vec![span(0, 3, Attribute::Link(link.into()))], vec![]).tap_target(1).unwrap()
}

#[test]
fn a_sword_link_is_an_entry_and_other_links_are_links() {
    let e = tap_model(vec![span(4, 5, Attribute::Link("sword://ChisStrongsHebrew/01893".into()))], vec![])
        .tap_target(5)
        .unwrap();
    assert!(e.kind == kind::ENTRY && e.key == "01893" && e.attributes["work"] == "ChisStrongsHebrew");
    assert_eq!(e.attributes["entry"], "01893");
    assert_eq!(link_target("sword://Robinson/HC%2FVvj3ms").key, "HC/Vvj3ms");
    assert_eq!(link_target("sword://Work%20Name/a%20b").attributes["work"], "Work Name");
    let web = link_target("https://example.org/x");
    assert!(web.kind == kind::LINK && web.key == "https://example.org/x");
}

#[test]
fn scripture_references_from_osis_and_thml_are_scripture_targets() {
    let osis = link_target("osis:Bible:John.3.16");
    assert!(osis.kind == kind::SCRIPTURE && osis.key == "John.3.16" && osis.attributes["work"] == "Bible");
    let bare = link_target("osis:Gen.1.1-Gen.1.3");
    assert!(bare.kind == kind::SCRIPTURE && bare.key == "Gen.1.1-Gen.1.3" && !bare.attributes.contains_key("work"));
    let thml = link_target("passage:Rom 3:23");
    assert!(thml.kind == kind::SCRIPTURE && thml.key == "Rom 3:23");
}

#[test]
fn a_verse_number_is_a_verse_target() {
    let t = tap_model(vec![span(0, 1, Attribute::VerseNumber(1))], vec![]).tap_target(0).unwrap();
    assert!(t.kind == kind::VERSE && t.key == "1");
}

#[test]
fn a_word_with_lexical_data_carries_it_and_its_reference() {
    let m = tap_model(vec![span(4, 3, Attribute::Word(lexical(Some("strong:H1"), Some("x:y"))))], vec![]);
    let t = m.tap_target(5).unwrap();
    assert!(t.kind == kind::WORD && t.attributes["lemma"] == "strong:H1" && t.attributes["morph"] == "x:y");
    let data = t.lexical_data.as_ref().unwrap();
    assert!(
        t.key == "H1" && data.strongs == [StrongsNumber { language: Some(Language::Hebrew), number: 1, suffix: None }]
    );
    assert_eq!(data.morphology, [MorphologyCode::new(Scheme::Other("x".into()), "y".into(), None)]);
    assert_eq!(t.context.word_index, Some(1));
    assert_eq!(t.context.word_reference(), Some(WordReference { passage: passage(), verse: 1, index: 1 }));
}

#[test]
fn a_words_key_is_its_first_strongs_number_else_its_morphology_else_its_lemma() {
    let key = |lemma: Option<&str>, morph: Option<&str>| {
        text("w", vec![span(0, 1, Attribute::Word(lexical(lemma, morph)))], vec![]).tap_target(0).unwrap().key
    };
    assert_eq!(key(Some("lemma.TR:και strong:G2532"), Some("robinson:CONJ")), "G2532");
    assert_eq!(key(Some("lemma.TR:και"), Some("robinson:CONJ")), "robinson:CONJ");
    assert_eq!(key(Some("lemma.TR:και"), None), "lemma.TR:και");
    assert_eq!(key(None, None), "");
}

#[test]
fn the_most_specific_thing_wins() {
    // a word, a verse number, a link and a marker all cover offset 5; the marker is chosen
    let m = tap_model(
        vec![
            span(4, 3, Attribute::Word(lexical(Some("strong:H1"), None))),
            span(0, 8, Attribute::VerseNumber(1)),
            span(3, 5, Attribute::Link("sword://A/b".into())),
            span(5, 1, Attribute::Strongs(strongs("strong:H9"))),
        ],
        vec![],
    );
    assert_eq!(m.tap_target(5).unwrap().kind, kind::STRONGS);
    assert_eq!(m.tap_target(4).unwrap().kind, kind::ENTRY);
    assert_eq!(m.tap_target(1).unwrap().kind, kind::VERSE);
}

#[test]
fn kinds_are_open() {
    let t = TapTarget::new("commentary", "John.3.16".into(), Default::default());
    assert_eq!(t.kind, "commentary");
    assert_eq!(kind::STRONGS, "strongs");
}

// A detail pane (TapTargetTests)

#[test]
fn sections_combine_with_titles_shifted_spans_and_unique_note_ids() {
    let a = ScriptureText::new(
        "first n".into(),
        vec![span(0, 5, Attribute::Italic), span(6, 1, Attribute::Footnote("1".into()))],
        vec![],
        vec![note("1", "A", &[], NoteKind::Footnote)],
        vec![],
    );
    let b = ScriptureText::new(
        "second n".into(),
        vec![span(7, 1, Attribute::Footnote("1".into()))],
        vec![],
        vec![note("1", "B", &[], NoteKind::Footnote)],
        vec![],
    );
    let c = DetailContent {
        title: "T".into(),
        sections: vec![
            DetailSection { title: Some("One".into()), text: a },
            DetailSection { title: Some("Two".into()), text: b },
        ],
    }
    .combined();
    assert_eq!(c.text, "One\nfirst n\n\nTwo\nsecond n");
    assert!(c.spans.iter().any(|s| s.attribute == Attribute::Bold));
    assert_eq!(
        c.notes.iter().map(|n| (n.id.as_str(), n.text.as_str())).collect::<Vec<_>>(),
        [("d1", "A"), ("d2", "B")]
    );
    let footnotes: Vec<&Span> = c.spans.iter().filter(|s| matches!(s.attribute, Attribute::Footnote(_))).collect();
    assert_eq!(footnotes.iter().map(|s| substring(&c, s.start, s.length)).collect::<Vec<_>>(), ["n", "n"]);
    assert_eq!(
        footnotes.iter().map(|s| s.attribute.clone()).collect::<Vec<_>>(),
        [Attribute::Footnote("d1".into()), Attribute::Footnote("d2".into())]
    );
    assert!(c.spans.iter().all(|s| s.start + s.length <= c.utf16_length()));
    assert_eq!(c.tap_target(footnotes[1].start).unwrap().attributes["text"], "B");
}

#[test]
fn a_section_with_no_title_or_an_empty_one_has_no_title_line_and_no_verses() {
    let section = |title: Option<&str>| DetailSection { title: title.map(str::to_string), text: bridge_sample() };
    let c = DetailContent { title: "T".into(), sections: vec![section(None), section(Some(""))] }.combined();
    assert_eq!(c.text, format!("{0}\n\n{0}", bridge_sample().text));
    assert!(c.verses.is_empty() && c.words.is_empty() && c.identity.is_none());
    assert!(is_ordered(&c.spans));
}

// Identity and references (PassageIdentityTests)

fn genesis1() -> PassageIdentity {
    PassageIdentity { work: "KJV".into(), versification: "KJV".into(), book: "Gen".into(), chapter: Some(1) }
}

fn identity_text(identity: Option<PassageIdentity>) -> ScriptureText {
    let mut t = ScriptureText::new(
        "In the beginning God".into(),
        vec![],
        vec![],
        vec![],
        vec![word(1, 0, 0, 2), word(1, 1, 3, 3), word(1, 2, 7, 9), word(2, 0, 17, 3)],
    );
    t.identity = identity;
    t
}

#[test]
fn an_anchor_becomes_a_reference_with_the_passage_it_belongs_to() {
    let m = identity_text(Some(genesis1()));
    let reference = m.reference(&m.words[2]).unwrap();
    assert_eq!(reference, WordReference { passage: genesis1(), verse: 1, index: 2 });
    assert_eq!(reference.osis_verse().as_deref(), Some("Gen.1.1"));
    assert_eq!(identity_text(None).reference(&m.words[0]), None);
}

#[test]
fn a_reference_finds_its_anchor_and_only_its_own() {
    let m = identity_text(Some(genesis1()));
    let at = |verse, index| m.anchor(&WordReference { passage: genesis1(), verse, index }).map(|w| w.start);
    assert_eq!(at(2, 0), Some(17));
    assert_eq!(at(1, 1), Some(3));
    assert_eq!((at(1, 9), at(7, 0)), (None, None));
    for other in [
        PassageIdentity { versification: "LXX".into(), ..genesis1() },
        PassageIdentity { work: "WEB".into(), ..genesis1() },
        PassageIdentity { book: "Exod".into(), ..genesis1() },
        PassageIdentity { chapter: Some(2), ..genesis1() },
    ] {
        assert_eq!(m.anchor(&WordReference { passage: other.clone(), verse: 1, index: 0 }), None, "{other:?}");
    }
    for anchor in &m.words {
        assert_eq!(m.anchor(&m.reference(anchor).unwrap()), Some(anchor));
    }
}

#[test]
fn a_reference_is_found_in_a_text_whose_verses_are_out_of_order() {
    // a reader's edition that moves a verse: 2 before 1
    let mut m = ScriptureText::new("b a".into(), vec![], vec![], vec![], vec![word(2, 0, 0, 1), word(1, 0, 2, 1)]);
    m.identity = Some(genesis1());
    assert_eq!(m.anchor(&WordReference { passage: genesis1(), verse: 2, index: 0 }).map(|w| w.start), Some(0));
    assert_eq!(m.anchor(&WordReference { passage: genesis1(), verse: 1, index: 0 }).map(|w| w.start), Some(2));
}

#[test]
fn a_text_with_an_identity_round_trips_through_json() {
    let m = identity_text(Some(genesis1()));
    assert_eq!(ScriptureText::from_json(&m.to_json()).unwrap(), m);
    let introduction = identity_text(Some(PassageIdentity { chapter: None, ..genesis1() }));
    assert_eq!(ScriptureText::from_json(&introduction.to_json()).unwrap(), introduction);
}

// Lexical data's tokens (LexicalDataTests)

#[test]
fn a_strongs_number_and_a_morphology_code_give_back_their_tokens() {
    assert_eq!(strongs("strong:H07225").token(), "strong:H7225");
    assert_eq!(StrongsNumber::parse(&strongs("strong:H7225b").token()), Some(strongs("strong:H7225b")));
    for token in
        ["robinson:N-NSF", "oshm:HVqp3ms", "strongMorph:TH8799", "He,Ncmsa", "x-other:abc", "N-NSF", "strongMorph:odd"]
    {
        assert_eq!(MorphologyCode::parse(token).unwrap().token(), token);
    }
    assert_eq!(MorphologyCode::parse("Robinson:N-NSF").unwrap().token(), "robinson:N-NSF");
}

#[test]
fn a_words_lemma_and_morphology_are_given_back_as_text() {
    let data = lexical(Some("strong:G2532 lemma.TR:και strong:G846"), Some("robinson:CONJ robinson:P-GSM"));
    assert_eq!(data.lemma_text().as_deref(), Some("strong:G2532 strong:G846 lemma.TR:και"));
    assert_eq!(data.morph_text().as_deref(), Some("robinson:CONJ robinson:P-GSM"));
    let none = lexical(None, None);
    assert!(none.is_empty() && none.lemma_text().is_none() && none.morph_text().is_none());
}

// The span order and the searches over it (SpanOrderTests)

#[test]
fn spans_given_out_of_order_are_found() {
    let model = text(
        &"x".repeat(40),
        vec![
            span(30, 1, Attribute::Bold),
            span(0, 2, Attribute::Bold),
            span(7, 2, Attribute::Link("osis:Gen.1.1".into())),
        ],
        vec![],
    );
    assert!(is_ordered(&model.spans));
    assert_eq!(model.tap_target(8).unwrap().kind, kind::SCRIPTURE);
}

/// Where several spans cover the offset the most specific wins (a marker over a link, a link over a verse number, a verse
/// number over a word), then the shortest, then the first in order: as when every span is read.
#[test]
fn overlapping_spans_are_found_from_anywhere_inside_them() {
    let s = "x".repeat(60);
    let spans = vec![
        span(0, 60, Attribute::RedLetter), // long, not tappable: does not hold up the search
        span(2, 30, Attribute::Link("osis:Gen.1.1".into())), // a long link over words
        span(4, 3, Attribute::Word(lexical(Some("strong:H1"), None))),
        span(8, 3, Attribute::Word(lexical(Some("strong:H2"), None))),
        span(9, 1, Attribute::Strongs(strongs("strong:H2"))), // a marker inside a word inside the link
        span(40, 2, Attribute::VerseNumber(2)),
        span(40, 2, Attribute::VerseNumber(3)), // a tie: the first in order wins
        span(50, 4, Attribute::Word(lexical(Some("strong:H3"), None))),
    ];
    let verses = vec![verse(1, 0, 40), verse(2, 40, 20)];
    let model = text(&s, spans.clone(), verses.clone());
    let at = |offset| model.tap_target(offset);
    assert_eq!(at(1), None);
    assert_eq!(at(5).unwrap().kind, kind::SCRIPTURE);
    assert_eq!(at(9).unwrap().kind, kind::STRONGS);
    assert_eq!(at(31).unwrap().kind, kind::SCRIPTURE);
    assert_eq!(at(32), None);
    assert_eq!(at(41).unwrap().key, "2");
    assert_eq!(at(52).unwrap().key, "H3");
    assert_eq!(at(52).unwrap().context.verse, Some(2));
    // every offset agrees with a model holding only the spans that cover it
    for offset in 0..60 {
        let covering = spans.iter().filter(|s| s.start <= offset && offset < s.start + s.length).cloned().collect();
        assert_eq!(at(offset), text(&s, covering, verses.clone()).tap_target(offset), "offset {offset}");
    }
}

/// Two verses with a heading, Strong's and morphology markers, a footnote and red letter: what copying and highlights meet.
fn verses_with_markers() -> ScriptureText {
    let s = "Psalm\n1Blessed<H835> are<V-PAI> the undefiled.a 2Blessed are they.";
    let at = |piece: &str| units(&s[..s.find(piece).unwrap()]);
    let (one, two) = (at("1Blessed"), at("2Blessed"));
    ScriptureText::new(
        s.into(),
        vec![
            span(0, 5, Attribute::Block(ParagraphRole::S1)),
            span(one, 1, Attribute::VerseNumber(1)),
            span(one + 1, 7, Attribute::Word(lexical(Some("strong:H835"), None))),
            span(at("<H835>"), 6, Attribute::Strongs(strongs("strong:H835"))),
            span(at("<V-PAI>"), 7, Attribute::Morph(MorphologyCode::parse("robinson:V-PAI").unwrap())),
            span(at("a 2"), 1, Attribute::Footnote("n1".into())),
            span(at("are<"), 3, Attribute::RedLetter),
            span(two, 1, Attribute::VerseNumber(2)),
        ],
        vec![verse(1, one, two - one - 1), verse(2, two, units(s) - two)],
        vec![note("n1", "Or perfect", &[], NoteKind::Footnote)],
        vec![],
    )
}

/// What copying is when every span is read and a marker's every unit dropped: the same rules as `copied_range`.
fn copied_by_reading_every_span(model: &ScriptureText, lower: usize, upper: usize) -> String {
    let units: Vec<u16> = model.text.encode_utf16().collect();
    let mut dropped = vec![false; units.len()];
    let (mut number_starts, mut number_ends) = (Vec::new(), Vec::new());
    for s in &model.spans {
        let end = (s.start + s.length).min(units.len());
        match s.attribute {
            Attribute::Footnote(_) | Attribute::Strongs(_) | Attribute::Morph(_) => {
                dropped[s.start..end].iter_mut().for_each(|d| *d = true)
            }
            Attribute::VerseNumber(_) => {
                number_starts.push(s.start);
                number_ends.push(end);
            }
            _ => {}
        }
    }
    let mut out: Vec<u16> = Vec::new();
    let ends_in_space = |out: &Vec<u16>| out.last().is_none_or(|&u| u == 0x20 || u == 0x0A);
    for i in lower..upper {
        if number_ends.contains(&i) && !dropped[i] && units[i] != 0x20 && units[i] != 0x0A && !ends_in_space(&out) {
            out.push(0x20);
        }
        if dropped[i] || units[i] == 0x2060 {
            continue;
        }
        if number_starts.contains(&i) && !ends_in_space(&out) {
            out.push(0x20);
        }
        out.push(units[i]);
    }
    let lines: Vec<String> = String::from_utf16_lossy(&out)
        .split('\n')
        .map(|l| l.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "))
        .collect();
    let lines: Vec<&String> = lines.iter().skip_while(|l| l.is_empty()).collect();
    let end = lines.iter().rposition(|l| !l.is_empty()).map_or(0, |i| i + 1);
    lines[..end].iter().map(|l| l.as_str()).collect::<Vec<_>>().join("\n")
}

#[test]
fn copying_any_range_leaves_out_the_same_markers_as_reading_every_span() {
    let model = verses_with_markers();
    let n = model.utf16_length();
    for start in 0..n {
        for end in start + 1..=n {
            let copied = model.copied_range(start as i64, (end - start) as i64);
            assert_eq!(copied.text, copied_by_reading_every_span(&model, start, end), "range {start}..<{end}");
        }
    }
    assert_eq!(model.copied_verse(1).unwrap().text, "1 Blessed are the undefiled.");
}

#[test]
fn a_verse_highlight_starts_at_its_marker() {
    let model = verses_with_markers();
    for v in [1, 2, 3] {
        let painted = model.resolve(&[highlight(HighlightTarget::Verse(v), HighlightStyle::bookmark(Some("#3478F6")))]);
        let expected: Vec<usize> = model
            .verses
            .iter()
            .filter(|r| r.contains(v))
            .map(|r| {
                model
                    .spans
                    .iter()
                    .find(|s| s.attribute == Attribute::VerseNumber(r.verse) && s.start == r.start)
                    .map_or(r.start, |s| s.start)
            })
            .collect();
        assert_eq!(painted.iter().map(|p| p.start).collect::<Vec<_>>(), expected, "verse {v}");
    }
}

#[test]
fn a_verse_highlight_leaves_out_a_break_or_space_before_its_number() {
    let m = text("a\n 2b", vec![span(3, 1, Attribute::VerseNumber(2))], vec![verse(2, 1, 4)]);
    let painted = m.resolve(&[highlight(HighlightTarget::Verse(2), HighlightStyle::search())]);
    assert_eq!(painted, [ResolvedHighlight { start: 3, length: 2, style: HighlightStyle::search() }]);
    let blank = text("a\n ", vec![], vec![verse(2, 1, 2)]);
    assert!(blank.resolve(&[highlight(HighlightTarget::Verse(2), HighlightStyle::search())]).is_empty());
}

// The style sheet (ScriptureStyleSheetTests)

/// The classic sheet as JSON, read as a value to change.
fn classic_value() -> Value {
    serde_json::from_str(&StyleSheet::classic().to_json()).unwrap()
}

fn sheet_from(value: &Value) -> StyleSheet {
    StyleSheet::from_json(&value.to_string()).unwrap()
}

#[test]
fn the_classic_sheet_is_scripture_viewers() {
    // the sheet ScriptureViewer 0.6.0 wrote (tools/save_rules.sh), read here
    let saved =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/classic-sheet.json"))
            .unwrap();
    assert_eq!(StyleSheet::from_json(&saved).unwrap(), StyleSheet::classic());
}

#[test]
fn the_classic_sheet_defines_every_role() {
    for role in ParagraphRole::ALL {
        assert!(StyleSheet::classic().blocks.contains_key(role), "{role:?}");
    }
}

#[test]
fn poetry_is_indented_by_level() {
    let sheet = StyleSheet::classic();
    let levels: Vec<f64> = [ParagraphRole::Q1, ParagraphRole::Q2, ParagraphRole::Q3, ParagraphRole::Q4]
        .map(|r| sheet.block(r).first_line_indent)
        .into();
    assert!(levels.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(sheet.block(ParagraphRole::Qr).alignment, Alignment::Trailing);
    assert_eq!(sheet.block(ParagraphRole::Mt1).alignment, Alignment::Center);
    assert!(sheet.block(ParagraphRole::S1).bold);
}

#[test]
fn a_missing_role_is_an_ordinary_paragraph_and_a_host_can_override_one_role() {
    let mut sheet = StyleSheet::classic();
    sheet.blocks.remove(&ParagraphRole::Ip);
    assert_eq!(sheet.block(ParagraphRole::Ip), Block::default());
    sheet.blocks.insert(ParagraphRole::Q1, Block { first_line_indent: 2.0, wrap_indent: 2.0, ..Block::default() });
    assert_eq!(sheet.block(ParagraphRole::Q1).wrap_indent, 2.0);
    assert_eq!(sheet.block(ParagraphRole::Q2), StyleSheet::classic().block(ParagraphRole::Q2));
}

#[test]
fn the_sheet_round_trips_through_json_with_roles_keyed_by_usfm_name() {
    let json = StyleSheet::classic().to_json();
    assert!(json.contains("\"q1\"") && json.contains("\"s1\""));
    assert_eq!(StyleSheet::from_json(&json).unwrap(), StyleSheet::classic());
}

#[test]
fn unknown_role_names_in_a_sheet_are_ignored() {
    let mut value = classic_value();
    value["blocks"]["zz-future-role"] = value["blocks"]["q1"].clone();
    assert_eq!(sheet_from(&value), StyleSheet::classic());
}

/// A sheet saved before ScriptureViewer 0.5.0: its roles `mt`, `ms` and `io` are `mt1`, `ms1` and `io1`, and
/// superscript and ruby take their defaults.
#[test]
fn a_sheet_saved_before_050_still_loads() {
    let mut value = classic_value();
    let o = value.as_object_mut().unwrap();
    o.remove("superscript");
    o.remove("rubyScale");
    let blocks = o["blocks"].as_object_mut().unwrap();
    let centred = blocks["pc"].clone();
    for (old, new) in [("mt", "mt1"), ("ms", "ms1"), ("io", "io1")] {
        blocks.insert(old.into(), centred.clone());
        blocks.remove(new);
    }
    let sheet = sheet_from(&value);
    for role in [ParagraphRole::Mt1, ParagraphRole::Ms1, ParagraphRole::Io1] {
        assert_eq!(sheet.block(role).alignment, Alignment::Center, "{role:?}");
    }
    assert_eq!(sheet.superscript, DEFAULT_SUPERSCRIPT);
    assert_eq!(sheet.ruby_scale, 0.5);
}

#[test]
fn a_numbered_role_name_wins_over_its_old_name() {
    let mut value = classic_value();
    value["blocks"]["mt"] = value["blocks"]["pr"].clone();
    assert_eq!(sheet_from(&value), StyleSheet::classic());
}

#[test]
fn a_sheet_saved_without_space_after_or_divine_name_scale_still_loads() {
    let mut value = classic_value();
    value.as_object_mut().unwrap().remove("divineNameScale");
    for block in value["blocks"].as_object_mut().unwrap().values_mut() {
        block.as_object_mut().unwrap().remove("spaceAfter");
    }
    let sheet = sheet_from(&value);
    assert_eq!(sheet.divine_name_scale, 0.85);
    assert_eq!(sheet.block(ParagraphRole::S1).space_after, 0.0);
}

#[test]
fn a_sheet_that_is_not_one_is_refused() {
    let mut value = classic_value();
    value["blocks"]["q1"]["alignment"] = "justified".into();
    assert!(StyleSheet::from_json(&value.to_string()).is_err());
    assert!(StyleSheet::from_json("{}").is_err());
    assert!(StyleSheet::from_json("[").is_err());
}

fn chapter(blocks: &[(ParagraphRole, usize, usize)]) -> ScriptureText {
    text(
        &"x".repeat(100),
        blocks.iter().map(|&(role, start, length)| span(start, length, Attribute::Block(role))).collect(),
        vec![],
    )
}

#[test]
fn resolved_blocks_carry_their_rules_in_order() {
    let resolved = StyleSheet::classic().resolve_blocks(&chapter(&[
        (ParagraphRole::S1, 0, 10),
        (ParagraphRole::Q1, 11, 20),
        (ParagraphRole::Qr, 32, 5),
    ]));
    assert_eq!(
        resolved.iter().map(|b| b.role).collect::<Vec<_>>(),
        [ParagraphRole::S1, ParagraphRole::Q1, ParagraphRole::Qr]
    );
    assert_eq!(resolved.iter().map(|b| b.start).collect::<Vec<_>>(), [0, 11, 32]);
    assert_eq!(resolved[1].style, StyleSheet::classic().block(ParagraphRole::Q1));
}

#[test]
fn consecutive_headings_of_the_same_role_have_no_gap_between_them() {
    let blocks = StyleSheet::classic().resolve_blocks(&chapter(&[
        (ParagraphRole::S1, 0, 10),
        (ParagraphRole::S1, 11, 10),
        (ParagraphRole::S2, 22, 5),
        (ParagraphRole::S1, 28, 5),
    ]));
    let s1 = StyleSheet::classic().block(ParagraphRole::S1);
    assert_eq!(blocks.iter().map(|b| b.space_before).collect::<Vec<_>>(), [s1.space_before, 0.0, 0.0, 0.0]);
    // the two s1 touch; where the role changes there is one gap, carried below the first
    assert_eq!(
        blocks.iter().map(|b| b.space_after).collect::<Vec<_>>(),
        [0.0, s1.space_after, s1.space_after, s1.space_after]
    );
}

#[test]
fn between_different_blocks_the_gap_is_the_larger_of_the_two_not_their_sum() {
    let mut sheet = StyleSheet::classic();
    sheet.blocks.insert(ParagraphRole::S1, Block { space_before: 0.4, space_after: 0.9, ..Block::default() });
    sheet.blocks.insert(ParagraphRole::Q1, Block { space_before: 0.5, ..Block::default() });
    let blocks = sheet.resolve_blocks(&chapter(&[(ParagraphRole::S1, 0, 5), (ParagraphRole::Q1, 6, 5)]));
    assert_eq!((blocks[0].space_after, blocks[1].space_before), (0.9, 0.0));
    sheet.blocks.insert(ParagraphRole::Q1, Block { space_before: 1.5, ..Block::default() });
    let blocks = sheet.resolve_blocks(&chapter(&[(ParagraphRole::S1, 0, 5), (ParagraphRole::Q1, 6, 5)]));
    assert_eq!((blocks[0].space_after, blocks[1].space_before), (1.5, 0.0));
}

#[test]
fn a_gap_of_text_between_same_role_blocks_keeps_the_space() {
    let blocks =
        StyleSheet::classic().resolve_blocks(&chapter(&[(ParagraphRole::S1, 0, 10), (ParagraphRole::S1, 40, 10)]));
    assert_eq!(blocks[1].space_before, StyleSheet::classic().block(ParagraphRole::S1).space_before);
    assert!(StyleSheet::classic().resolve_blocks(&text("abc", vec![span(0, 3, Attribute::Italic)], vec![])).is_empty());
}

#[test]
fn every_heading_role_is_left_aligned_and_the_levels_are_told_apart() {
    let sheet = StyleSheet::classic();
    for role in [
        ParagraphRole::Cl,
        ParagraphRole::Ms1,
        ParagraphRole::Mr,
        ParagraphRole::S1,
        ParagraphRole::R,
        ParagraphRole::D,
        ParagraphRole::Qa,
    ] {
        let block = sheet.block(role);
        assert_eq!(block.alignment, Alignment::Leading, "{role:?}");
        assert!(block.bold || block.italic, "{role:?}");
    }
    assert!(sheet.block(ParagraphRole::Mt1).size_scale > sheet.block(ParagraphRole::Ms1).size_scale);
    assert!(sheet.block(ParagraphRole::Ms1).size_scale > sheet.block(ParagraphRole::S1).size_scale);
    let (s1, s2, s3) = (sheet.block(ParagraphRole::S1), sheet.block(ParagraphRole::S2), sheet.block(ParagraphRole::S3));
    assert!(s1.bold && !s1.italic && s2.bold && s2.italic && !s3.bold && s3.italic);
    assert!(sheet.block(ParagraphRole::D).italic && !sheet.block(ParagraphRole::D).bold);
    assert!(sheet.block(ParagraphRole::Ph1).first_line_indent < sheet.block(ParagraphRole::Ph1).wrap_indent);
    assert_eq!(sheet.block(ParagraphRole::M), Block::default());
    for role in [
        ParagraphRole::Q1,
        ParagraphRole::Qm3,
        ParagraphRole::Li4,
        ParagraphRole::Lim1,
        ParagraphRole::Io1,
        ParagraphRole::Iq1,
    ] {
        assert_eq!(sheet.block(role).wrap_indent, sheet.block(role).first_line_indent, "{role:?}");
    }
}

// Validation and JSON (Transpile's EncodedTextTests)

/// The model `fixtures/provider_example.json` holds, made by hand: what a provider that knows nothing of encoded text
/// writes.
fn provider_example() -> ScriptureText {
    let data = LexicalData {
        strongs: vec![StrongsNumber { language: Some(Language::Hebrew), number: 7225, suffix: None }],
        morphology: vec![MorphologyCode::new(Scheme::Oshm, "HR/Ncfsa".into(), None)],
        unrecognised: vec![],
    };
    let mut t = ScriptureText::new(
        "A Psalm of 𝔇avid\n1 In the beginning LORD spoke* 2-3 Let there be light. John 1:1.".into(),
        vec![
            span(0, 17, Attribute::Block(ParagraphRole::S1)),
            span(18, 1, Attribute::VerseNumber(1)),
            span(20, 2, Attribute::Word(data)),
            span(37, 4, Attribute::DivineName),
            span(47, 1, Attribute::Footnote("n1".into())),
            span(49, 3, Attribute::VerseNumber(2)),
            span(53, 18, Attribute::RedLetter),
            span(73, 8, Attribute::Link("John.1.1".into())),
        ],
        vec![verse(1, 18, 30), VerseRange::new(2, 49, 33, Some(3), None)],
        vec![note("n1", "Or, said.", &[], NoteKind::Footnote)],
        vec![word(1, 0, 20, 2), word(1, 1, 23, 3), word(1, 2, 27, 9), word(1, 3, 37, 4), word(1, 4, 42, 5)],
    );
    t.identity = Some(PassageIdentity {
        work: "EXAMPLE".into(),
        versification: "KJV".into(),
        book: "Ps".into(),
        chapter: Some(1),
    });
    t
}

/// A provider's JSON, written by hand with only what it needs (a note with no kind or references, a verse with no label,
/// a span of a kind no reader knows, keys no reader knows), reads as the model it describes and keeps the rules.
#[test]
fn a_providers_json_reads_as_the_model_it_describes() {
    let json =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/provider_example.json"))
            .unwrap();
    let model = ScriptureText::from_json(&json).unwrap();
    assert_eq!(model, provider_example());
    assert!(model.validation_problems().is_empty());
    assert_eq!(model.tap_target(21).unwrap().lexical_data.unwrap().strongs[0].display(), "H7225");
    assert_eq!(model.verse_range_containing(3).unwrap().display_number(), "2-3");
}

#[test]
fn the_smallest_json_is_text() {
    let model = ScriptureText::from_json(r#"{"text": "In the beginning"}"#).unwrap();
    assert_eq!(model, text("In the beginning", vec![], vec![]));
    assert!(model.validation_problems().is_empty());
}

#[test]
fn json_that_is_not_a_text_is_refused() {
    for bad in [
        "",
        "[]",
        r#"{"spans": []}"#,
        r#"{"text": 3}"#,
        r#"{"text": "x", "spans": [{"start": -1, "length": 1, "kind": "bold"}]}"#,
        r#"{"text": "x", "spans": [{"start": 1.5, "length": 1, "kind": "bold"}]}"#,
        r#"{"text": "x", "spans": [{"start": 0, "length": 1}]}"#,
        r#"{"text": "x", "spans": [{"start": 0, "length": 1, "kind": "verseNumber"}]}"#,
        r#"{"text": "x", "spans": [{"start": 0, "length": 1, "kind": "strongs", "number": {"language": "latin", "number": 1}}]}"#,
        r#"{"text": "x", "notes": [{"id": "n", "text": "t", "kind": "aside"}]}"#,
        r#"{"text": "x", "identity": {"work": "W"}}"#,
        r#"{"text": "x", "words": [{"verse": 1, "index": 0, "start": 0}]}"#,
    ] {
        assert!(ScriptureText::from_json(bad).is_err(), "{bad}");
    }
    // left out, as the Swift left them out: a block of a role not known, a span of a kind not known
    let read = ScriptureText::from_json(
        r#"{"text": "x", "spans": [{"start": 0, "length": 1, "kind": "block", "role": "zz"}, {"start": 0, "length": 1, "kind": "glow"}]}"#,
    )
    .unwrap();
    assert!(read.spans.is_empty());
    // a role's old name, a Strong's number's empty suffix and a morphology code's empty language
    let read = ScriptureText::from_json(
        r#"{"text": "x", "spans": [{"start": 0, "length": 1, "kind": "block", "role": "mt"},
            {"start": 0, "length": 1, "kind": "strongs", "number": {"number": 5, "suffix": ""}},
            {"start": 0, "length": 1, "kind": "morph", "code": {"code": "N", "language": ""}}]}"#,
    )
    .unwrap();
    assert_eq!(
        read.spans.iter().map(|s| s.attribute.clone()).collect::<Vec<_>>(),
        [
            Attribute::Block(ParagraphRole::Mt1),
            Attribute::Strongs(StrongsNumber { language: None, number: 5, suffix: None }),
            Attribute::Morph(MorphologyCode::new(Scheme::Other(String::new()), "N".into(), None)),
        ]
    );
}

/// A text that breaks each rule is told so.
#[test]
fn each_broken_rule_is_named() {
    let model = ScriptureText::new(
        "𝔇a b\nc".into(), // 𝔇 is two UTF-16 units (0 and 1); a 2, space 3, b 4, line end 5, c 6
        vec![
            span(1, 2, Attribute::Bold),
            span(3, 1, Attribute::Block(ParagraphRole::S1)),
            span(6, 1, Attribute::VerseNumber(2)),
            span(5, 9, Attribute::Footnote("x".into())),
        ],
        vec![verse(1, 2, 3), verse(2, 4, 3)],
        vec![note("n", "a", &[], NoteKind::Footnote), note("n", "b", &[], NoteKind::Footnote)],
        vec![word(1, 1, 2, 1), word(2, 0, 2, 1), word(1, 1, 4, 1)],
    );
    assert_eq!(
        model.validation_problems(),
        [
            "note n: the id is used twice",
            "span 0 (bold): splits a character's two UTF-16 units",
            "span 1 (block): does not cover whole lines",
            "span 2 (footnote): ends at 14, past the text's 7 UTF-16 units",
            "span 2 (footnote): no note has the id x",
            "span 3 (verseNumber 2): not at the start of a range of verse 2",
            "verse 2: starts at 4, inside the verse before it (which ends at 5)",
            "word 0 of verse 2: starts at 2, inside the word before it (which ends at 3)",
            "word 0 of verse 2: at 2, not inside a range of verse 2",
            "word 1 of verse 1: not after word 1 of the verse, numbering its words upwards",
        ]
    );
}

/// The two rules eased from ScriptureViewer's: a canonical heading's words (a psalm's title) may come before their verse,
/// and a verse's word numbers may skip (a reading not shown keeps its words' numbers). A word outside its verse in any
/// other block is still told.
#[test]
fn a_psalm_title_and_skipped_word_numbers_keep_the_rules() {
    let title = ScriptureText::new(
        "A psalm\nSing".into(),
        vec![span(0, 7, Attribute::Block(ParagraphRole::D)), span(8, 4, Attribute::Block(ParagraphRole::M))],
        vec![verse(1, 8, 4)],
        vec![],
        vec![word(1, 0, 0, 1), word(1, 1, 2, 5), word(1, 4, 8, 4)],
    );
    assert_eq!(title.validation_problems(), Vec::<String>::new());
    let elsewhere = ScriptureText::new(
        "A psalm\nSing".into(),
        vec![span(0, 7, Attribute::Block(ParagraphRole::S1)), span(8, 4, Attribute::Block(ParagraphRole::M))],
        vec![verse(1, 8, 4)],
        vec![],
        vec![word(1, 0, 0, 1), word(1, 1, 8, 4)],
    );
    assert_eq!(elsewhere.validation_problems(), ["word 0 of verse 1: at 0, not inside a range of verse 1"]);
}

#[test]
fn a_backwards_bridge_read_from_json_is_told_and_at_most_100_problems_are() {
    let model = ScriptureText::from_json(
        r#"{"text": "abc", "verses": [{"verse": 5, "lastVerse": 3, "start": 0, "length": 3}]}"#,
    )
    .unwrap();
    assert_eq!(model.validation_problems(), ["verse 5-3: the bridge's last verse 3 is not after its first"]);
    let many = text("x", (0..150).map(|_| span(0, 9, Attribute::Bold)).collect(), vec![]);
    assert_eq!(many.validation_problems().len(), 100);
}

// Every text of ebtext's fixtures (Transpile's tests over its fixtures, which ebtext made)

/// Every chapter of the fixtures' Bibles and commentaries, and of the USFM sample, presented as the reader's defaults
/// and with every option on, each verse on its own line, through the encoded bytes as the apps get it.
fn fixture_texts() -> Vec<(String, ScriptureText)> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let all = Presentation {
        strongs: true,
        morphology: true,
        verse_per_line: true,
        transforms: TextTransforms { greek_accents: false, hebrew_points: false, hebrew_cantillation: false },
        ..Presentation::default()
    };
    let through_bytes = |t: ScriptureText| encoded::decode(&encoded::encode(&t)).unwrap();
    let mut out = Vec::new();
    let mut names: Vec<_> = std::fs::read_dir(&fixtures).unwrap().flatten().map(|e| e.path()).collect();
    names.sort();
    for path in names.into_iter().filter(|p| p.extension().is_some_and(|e| e == "raw")) {
        let module = RawModule::parse(&std::fs::read(&path).unwrap());
        if module.kind == support::Kind::Dictionary {
            continue;
        }
        for (book, n, entries) in &module.units {
            let entries: Vec<(u32, &str)> = entries.iter().map(|(v, t)| (*v, t.as_str())).collect();
            let Some(mut parsed) = parse_chapter(&entries, module.facts, module.kind == support::Kind::Commentary)
            else {
                continue;
            };
            parsed.full.identity = Some(PassageIdentity {
                work: module.name.clone(),
                versification: "KJV".into(),
                book: book.clone(),
                chapter: Some(*n as u32),
            });
            for (name, options) in [("defaults", &Presentation::default()), ("all", &all)] {
                out.push((format!("{} {book} {n} {name}", module.name), through_bytes(parsed.present(options))));
            }
        }
    }
    let bible = ebtext::usfm::Bible::open(&fixtures.join("usfm-sample")).unwrap();
    for file in &bible.books {
        let book = bible.book(file).unwrap();
        for &chapter in &file.chapters {
            let parsed = book.chapter(chapter).unwrap();
            for (name, options) in [("defaults", &Presentation::default()), ("all", &all)] {
                out.push((format!("usfm {} {chapter} {name}", file.book.osis), through_bytes(parsed.present(options))));
            }
        }
    }
    assert!(out.len() > 30, "only {} texts", out.len());
    out
}

/// Every text the library makes keeps the rules a provider is held to, and comes back the same from JSON.
#[test]
fn every_fixture_keeps_the_rules_and_comes_back_from_json() {
    for (name, text) in fixture_texts() {
        assert_eq!(text.validation_problems(), Vec::<String>::new(), "{name}");
        assert_eq!(ScriptureText::from_json(&text.to_json()).as_ref(), Ok(&text), "{name}");
    }
}

/// A tap's search finds what reading every span would: at every offset of every fixture, the target a model holding only
/// the spans that cover the offset gives, and its verse and word are the ones that hold the offset.
#[test]
fn a_tap_finds_what_a_full_read_would() {
    let mut checked = 0;
    for (name, model) in fixture_texts() {
        assert!(is_ordered(&model.spans), "{name}");
        let finder = ebtext::TapFinder::new(&model);
        for offset in 0..model.utf16_length() {
            let covering: Vec<Span> =
                model.spans.iter().filter(|s| s.start <= offset && offset < s.start + s.length).cloned().collect();
            let alone = ScriptureText { spans: covering, ..model.clone() };
            let found = finder.at(offset);
            assert_eq!(found, alone.tap_target(offset), "{name}: offset {offset}");
            if let Some(found) = found {
                let written = ebtext::json::tap_target(&found);
                assert_eq!(ebtext::json::read_tap_target(&written).as_ref(), Ok(&found), "{name}: offset {offset}");
                let holds = |start: usize, length: usize| start <= offset && offset < start + length;
                let verse = model.verses.iter().find(|v| holds(v.start, v.length)).map(|v| v.verse);
                let word = model.words.iter().find(|w| holds(w.start, w.length)).map(|w| w.index);
                assert_eq!((found.context.verse, found.context.word_index), (verse, word), "{name}: offset {offset}");
                checked += 1;
            }
        }
    }
    assert!(checked > 10_000, "only {checked}");
}

/// A tap target a host makes by hand needs only its kind and key; the rest may be missing or null.
#[test]
fn a_tap_target_made_by_hand_reads_with_only_its_kind_and_key() {
    let read = |text: &str| ebtext::json::read_tap_target(&serde_json::from_str::<Value>(text).unwrap());
    let target = read(r#"{"kind": "strongs", "key": "H7225"}"#).unwrap();
    assert_eq!((target.kind.as_str(), target.key.as_str(), target.context.offset), ("strongs", "H7225", 0));
    assert!(target.attributes.is_empty() && target.strongs.is_none() && target.context.passage.is_none());
    let target = read(
        r#"{"kind": "entry", "key": "Grace", "attributes": {"work": "Easton", "gone": null},
            "context": {"offset": 4, "verse": null, "passage": {"work": "KJV", "versification": "KJV", "book": "Gen"}},
            "strongs": {"language": "hebrew", "number": 7225}, "lexicalData": {}}"#,
    )
    .unwrap();
    assert_eq!(target.attributes.get("work").map(String::as_str), Some("Easton"));
    assert_eq!(target.attributes.len(), 1);
    assert_eq!((target.context.offset, target.context.passage.as_ref().map(|p| p.chapter)), (4, Some(None)));
    assert_eq!(target.strongs.map(|n| n.number), Some(7225));
    assert_eq!(target.lexical_data, Some(LexicalData::default()));
    for wrong in
        [r#"{"kind": "strongs"}"#, r#"{"key": "x"}"#, r#"{"kind": "x", "key": "y", "attributes": {"a": 1}}"#, "[]"]
    {
        assert!(read(wrong).is_err(), "{wrong}");
    }
}

/// A verse is found, painted and copied alone; a range is painted as given, one outside the text not at all.
#[test]
fn a_verse_is_found_painted_and_copied_alone() {
    let (_, model) = fixture_texts().into_iter().find(|(name, _)| name == "KJVZip John 3 defaults").unwrap();
    let range = model.verse_range_containing(16).unwrap().clone();
    assert!(range.verse == 16 && range.contains(16) && !range.contains(15) && !range.contains(17));
    let painted = model.resolve(&[highlight(HighlightTarget::Verse(16), HighlightStyle::bookmark(Some("#3478F6")))]);
    assert_eq!(painted.len(), 1);
    let words = substring(&model, painted[0].start, painted[0].length);
    assert!(words.starts_with("16For God so loved"), "{words}");
    let copied = model.copied_verse(16).unwrap();
    assert!(copied.text.starts_with("16 For God so loved") && !copied.text.contains("17"), "{}", copied.text);
    assert_eq!(copied.verses, Some(16..=16));
    let marked = model.resolve(&[
        highlight(HighlightTarget::Range { start: range.start as i64, length: 3 }, HighlightStyle::search()),
        highlight(HighlightTarget::Range { start: model.utf16_length() as i64, length: 100 }, HighlightStyle::search()),
    ]);
    assert_eq!(marked, [ResolvedHighlight { start: range.start, length: 3, style: HighlightStyle::search() }]);
}
