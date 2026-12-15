// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The parsers: a module's markup and a USFM Bible's books made into the reader's
//! text and the search's. A Rust port of ScriptureViewer's parsers (its `ScriptureTextMarkup`, `ScriptureTextBuilding`,
//! `ScriptureTextOSIS`, `ScriptureTextGBF`, `ScriptureTextThML`, `ScriptureTextTEI`, `ScriptureTextPlain` and
//! `ScriptureTextUSFM`, with `TextTransforms` and a USFM Bible's versification, at ScriptureViewer 0.3.3, its last
//! release with parsers). Each chapter is parsed once into a `ParsedText` (every heading, note marker and Strong's
//! marker written, with gates saying which option shows which) and presented for the reader's options (`present`); the
//! apps get it as encoded text (`encoded`), and the search indexes the words of the same parse. The text's rules, which
//! the viewers ask of it, are here too, ported from ScriptureViewer 0.6.0's model (eBiblia's E54): where a tap lands
//! (`tap`), what a copy gives (`copying`), which ranges a highlight paints (`highlight`), what is wrong with a text
//! (`validation`), the text as JSON (`json`), the style sheet and a chapter's paragraphs resolved with it (`style`), and
//! a detail pane's text (`detail`). Only drawing stays in the viewers.
//!
//! Checked against its accepted reading of the fixtures and of every chapter and entry of the corpus's modules and USFM
//! Bibles, established from ScriptureViewer 0.3.3 run unchanged (`docs/ARCHITECTURE.md` §8). ScriptureViewer is Logos
//! Hub's own (MPL-2.0), as is this port.

pub mod builder;
pub mod copying;
pub mod detail;
pub mod dump;
pub mod encoded;
pub mod gbf;
pub mod highlight;
pub mod json;
pub mod markup;
pub mod model;
pub mod osis;
pub mod plain;
pub mod present;
pub mod style;
pub mod tap;
pub mod tei;
mod text_buffer;
pub mod thml;
pub mod transforms;
pub mod unicode;
mod unicode_tables;
pub mod usfm;
mod usfm_files;
pub mod validation;

pub use copying::CopiedText;
pub use detail::{DetailContent, DetailSection};
pub use highlight::{Highlight, HighlightStyle, HighlightTarget, ResolvedHighlight};
pub use json::JsonError;
pub use model::{
    Attribute, Gate, GateKind, Language, LexicalData, MorphologyCode, Note, NoteKind, ParagraphRole, ParsedText,
    PassageIdentity, Scheme, ScriptureText, Span, StrongsNumber, VerseRange, WordAnchor, WordReference,
};
pub use osis::{OsisOptions, Variants};
pub use present::Presentation;
pub use style::{Alignment, Block, ColorRole, ResolvedBlock, StyleSheet, Superscript};
pub use tap::{TapContext, TapFinder, TapTarget};
pub use transforms::TextTransforms;

/// What a text is, which decides whether it has verses and where their numbers go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// A Bible's chapter.
    Chapter,
    /// A commentary's chapter: each verse's number on its own line.
    Commentary,
    Dictionary,
    Devotional,
    About,
}

impl Profile {
    /// Only Bible chapters and commentaries have verses.
    pub fn builds_verse_ranges(self) -> bool {
        matches!(self, Profile::Chapter | Profile::Commentary)
    }
}

/// The markup a module's entries are written in (the conf's `SourceType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceType {
    Osis,
    Thml,
    Gbf,
    Tei,
    /// No `SourceType` (or one not known): plain text.
    Plain,
}

impl SourceType {
    /// From the conf's value, compared without case and with spaces and tabs around it trimmed, as the apps read it.
    pub fn from_conf(value: Option<&str>) -> SourceType {
        match value.unwrap_or("").trim_matches([' ', '\t']).to_lowercase().as_str() {
            "osis" => SourceType::Osis,
            "thml" => SourceType::Thml,
            "gbf" => SourceType::Gbf,
            "tei" => SourceType::Tei,
            _ => SourceType::Plain,
        }
    }
}

/// The entries of a chapter the reader shows, in order (the apps' rule): an entry with nothing but white space is left
/// out, and so is one the same as the entry read before it (after its leading white space), shown or not.
pub fn shown_entries<'a>(entries: &[(u32, &'a str)]) -> Vec<(u32, &'a str)> {
    let mut result = Vec::new();
    let mut previous = "";
    for &(verse, text) in entries {
        let trimmed = text.trim_start_matches(|c: char| unicode::is_white_space(c as u32));
        if !trimmed.is_empty() && trimmed != previous {
            result.push((verse, text));
        }
        previous = trimmed;
    }
    result
}

/// A module's facts the parse needs (what the apps' reader takes from its conf).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModuleFacts {
    pub source_type: SourceType,
    /// The conf's `OSISqToTick`: on unless it says false.
    pub osis_q_to_tick: bool,
}

/// A chapter of a Bible or commentary, parsed once as the apps' reader parses it (ScriptureViewer's
/// `ScriptureModuleSource.chapter`): `entries` are every entry of the chapter, `(verse, text)` with the introduction as
/// verse 0, as the module gives them; the repeated and empty ones are left out here. None for TEI, which the apps read
/// as SWORD's own plain text (a dictionary format; no verse-keyed module uses it).
pub fn parse_chapter(entries: &[(u32, &str)], facts: ModuleFacts, commentary: bool) -> Option<ParsedText> {
    let profile = if commentary { Profile::Commentary } else { Profile::Chapter };
    let shown = shown_entries(entries);
    let options = OsisOptions { quote_marks: facts.osis_q_to_tick, ..OsisOptions::default() };
    Some(match facts.source_type {
        SourceType::Plain => plain::parse_chapter(&shown, plain::LineBreaks::Reflow, profile),
        SourceType::Tei => return None,
        SourceType::Thml => thml::parse_chapter(&shown, profile),
        SourceType::Gbf => gbf::parse_chapter(&shown, options, profile),
        SourceType::Osis => osis::parse_chapter(&shown, options, profile),
    })
}

/// A dictionary's (or a devotional's) entry, or what a commentary says on one verse, as the apps' study pages parse and
/// present it (PocketSword's `EBStudyResolver.parse`): OSIS and GBF presented for `options` (the apps pass every option
/// off), TEI and ThML with the default presentation whatever the options, plain text as it is. `profile` is
/// `Profile::Commentary` for a commentary's verse (an OSIS entry is then read as verse 0 of a chapter), else
/// `Profile::Dictionary`.
pub fn entry_text(
    raw: &str,
    module: &str,
    facts: ModuleFacts,
    profile: Profile,
    options: &Presentation,
) -> ScriptureText {
    let osis_options = OsisOptions { quote_marks: facts.osis_q_to_tick, ..OsisOptions::default() };
    match facts.source_type {
        SourceType::Tei => tei::parse(raw, Some(module)).present(&Presentation::default()),
        SourceType::Osis => osis::parse_chapter(&[(0, raw)], osis_options, profile).present(options),
        SourceType::Plain => plain::parse(raw, plain::LineBreaks::Reflow).full,
        SourceType::Thml => thml::parse(raw).present(&Presentation::default()),
        SourceType::Gbf => gbf::parse(raw, osis_options).present(options),
    }
}

/// One verse with no number or heading around it, for a place that quotes a verse (ScriptureViewer's
/// `ScriptureModuleSource.verse`: the apps' unlock screen): OSIS read as verse 0 of a chapter and GBF presented for
/// `options`; ThML with its notes as `options.footnotes` says and no markers; plain text as it is. None for TEI, which
/// the apps read through text that gives no verses.
pub fn quoted_verse(raw: &str, facts: ModuleFacts, options: &Presentation) -> Option<ScriptureText> {
    let osis_options = OsisOptions { quote_marks: facts.osis_q_to_tick, ..OsisOptions::default() };
    Some(match facts.source_type {
        SourceType::Osis => osis::parse_chapter(&[(0, raw)], osis_options, Profile::Chapter).present(options),
        SourceType::Thml => {
            let shown = Presentation {
                footnotes: options.footnotes,
                cross_references: options.footnotes,
                ..Presentation::default()
            };
            thml::parse(raw).present(&shown)
        }
        SourceType::Gbf => gbf::parse(raw, osis_options).present(options),
        SourceType::Plain => plain::parse(raw, plain::LineBreaks::Reflow).full,
        SourceType::Tei => return None,
    })
}

/// One verse's words as the reader shows them, or a psalm's title, for the search and its result
/// rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerseText {
    /// The verse; for a title, the verse it stands before (0 when none follows it).
    pub verse: u32,
    /// The last verse of a bridge.
    pub last_verse: Option<u32>,
    /// A canonical title ("A Psalm of David, when he fled from Absalom"), found as a title of its own, not as a verse.
    pub title: bool,
    /// The text, without the verse's number.
    pub text: String,
    /// The Strong's numbers of its words, each once, in the order first met.
    pub strongs: Vec<StrongsNumber>,
}

/// The verses of a presented chapter (present it with `Presentation::words_only()` for the words alone), in the
/// text's order: each verse range's text without its number, and each canonical title outside the verses (the reader
/// writes a psalm's title before its first verse's number) as a title of its own; with the Strong's numbers of the
/// words in each. A word outside both goes with the verse range before it, as ScriptureViewer's own index has it.
pub fn verse_texts(text: &ScriptureText) -> Vec<VerseText> {
    let units: Vec<u16> = text.text.encode_utf16().collect();
    let numbers: Vec<&Span> = text.spans.iter().filter(|s| matches!(s.attribute, Attribute::VerseNumber(_))).collect();
    // the text of [start, end) without the verse numbers in it, its ends trimmed
    let words = |start: usize, end: usize| {
        let end = end.min(units.len());
        let mut kept: Vec<u16> = Vec::with_capacity(end.saturating_sub(start));
        let mut k = start.min(end);
        for span in &numbers {
            if span.start >= k && span.start < end {
                kept.extend_from_slice(&units[k..span.start]);
                k = (span.start + span.length).min(end);
            }
        }
        kept.extend_from_slice(&units[k..end]);
        String::from_utf16_lossy(&kept).trim_matches(|c: char| unicode::is_white_space(c as u32)).to_string()
    };
    let in_a_verse = |offset: usize| text.verses.iter().any(|v| v.start <= offset && offset < v.start + v.length);
    let titles: Vec<&Span> = text
        .spans
        .iter()
        .filter(|s| s.attribute == Attribute::Block(ParagraphRole::D) && !in_a_verse(s.start))
        .collect();

    // (start, item) for the verses and the titles, then in the text's order
    let mut items: Vec<(usize, VerseText)> = text
        .verses
        .iter()
        .map(|range| {
            let item = VerseText {
                verse: range.verse,
                last_verse: range.last_verse,
                title: false,
                text: words(range.start, range.start + range.length),
                strongs: Vec::new(),
            };
            (range.start, item)
        })
        .collect();
    for span in &titles {
        let end = span.start + span.length;
        let verse = text.verses.iter().find(|v| v.start >= end).map(|v| v.verse).unwrap_or(0);
        let item =
            VerseText { verse, last_verse: None, title: true, text: words(span.start, end), strongs: Vec::new() };
        items.push((span.start, item));
    }
    items.sort_by_key(|(start, item)| (*start, !item.title));
    let verse_items: Vec<usize> = (0..items.len()).filter(|&i| !items[i].1.title).collect();

    for span in &text.spans {
        let Attribute::Word(data) = &span.attribute else { continue };
        let title = titles.iter().position(|t| t.start <= span.start && span.start < t.start + t.length);
        let index = match title {
            Some(t) => items.iter().position(|(start, item)| item.title && *start == titles[t].start),
            None => {
                // the verse range that holds the word's start: the last one starting at or before it
                let before = verse_items.partition_point(|&i| items[i].0 <= span.start);
                (before > 0).then(|| verse_items[before - 1])
            }
        };
        let Some(index) = index else { continue };
        let strongs = &mut items[index].1.strongs;
        for number in &data.strongs {
            if !strongs.contains(number) {
                strongs.push(number.clone());
            }
        }
    }
    items.into_iter().map(|(_, item)| item).collect()
}

/// A chapter's items for the search: `verse_texts` of the chapter presented with the words alone,
/// with the Strong's numbers taken from the full parse, so a number on a word the translation does not render (the KJV's
/// `<w lemma="strong:G3056"/>`, whose marker the reader shows with Strong's numbers on) is found as SWORD finds it.
pub fn search_items(parsed: &ParsedText) -> Vec<VerseText> {
    let mut items = verse_texts(&parsed.present(&Presentation::words_only()));
    let full = verse_texts_with_markers(&parsed.full);
    if full.len() == items.len() {
        for (item, from) in items.iter_mut().zip(full) {
            for number in from.strongs {
                if !item.strongs.contains(&number) {
                    item.strongs.push(number);
                }
            }
        }
    }
    items
}

/// A verse's words (or a psalm's title's) as the search reads them, each letter with its place in the chapter's whole text
/// (`ParsedText::full`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchedVerse {
    pub text: String,
    /// For each letter of `text`, the byte it starts at and its UTF-16 place in the whole text.
    letters: Vec<(usize, usize)>,
    /// The verse's range of the whole text.
    start: usize,
    end: usize,
}

impl SearchedVerse {
    /// Where the bytes `start..end` of `text` are in the whole text, as (start, length): more than one range where a
    /// marker or note letter stands among them.
    pub fn places(&self, start: usize, end: usize) -> Vec<(usize, usize)> {
        let from = self.letters.partition_point(|&(byte, _)| byte < start);
        let to = self.letters.partition_point(|&(byte, _)| byte < end);
        let mut out: Vec<(usize, usize)> = Vec::new();
        for &(byte, place) in &self.letters[from..to] {
            let length = self.text[byte..].chars().next().map_or(0, char::len_utf16);
            match out.last_mut() {
                Some(last) if last.0 + last.1 == place => last.1 += length,
                _ => out.push((place, length)),
            }
        }
        out
    }

    /// Whether a span of the whole text starts in the verse.
    pub fn holds(&self, span: &Span) -> bool {
        (self.start..self.end).contains(&span.start)
    }
}

/// The verses and titles of a chapter as `search_items` gives their words, in the text's order, with where the words are:
/// for marking in the reader's text what a search found.
pub fn searched_verses(parsed: &ParsedText) -> Vec<SearchedVerse> {
    let full = &parsed.full;
    let units: Vec<u16> = full.text.encode_utf16().collect();
    let words_only = Presentation::words_only();
    let mut read = vec![true; units.len()];
    let numbers = full.spans.iter().filter(|s| matches!(s.attribute, Attribute::VerseNumber(_)));
    let hidden = parsed.gates.iter().filter(|g| !words_only.shows(g.kind)).map(|g| (g.start, g.length));
    for (start, length) in hidden.chain(numbers.map(|s| (s.start, s.length))) {
        let end = (start + length).min(units.len());
        read[start.min(end)..end].fill(false);
    }
    let in_a_verse = |offset: usize| full.verses.iter().any(|v| v.start <= offset && offset < v.start + v.length);
    let titles =
        full.spans.iter().filter(|s| s.attribute == Attribute::Block(ParagraphRole::D) && !in_a_verse(s.start));
    let mut ranges: Vec<(usize, usize)> = full.verses.iter().map(|v| (v.start, v.start + v.length)).collect();
    ranges.extend(titles.map(|s| (s.start, s.start + s.length)));
    ranges.sort_unstable();
    let verse = |(start, end): (usize, usize)| {
        let end = end.min(units.len());
        let mut verse = SearchedVerse { text: String::new(), letters: Vec::new(), start, end };
        let mut place = start;
        for letter in char::decode_utf16(units[start.min(end)..end].iter().copied()) {
            let letter = letter.unwrap_or(char::REPLACEMENT_CHARACTER);
            if read[place] {
                verse.letters.push((verse.text.len(), place));
                verse.text.push(letter);
            }
            place += letter.len_utf16();
        }
        verse
    };
    ranges.into_iter().map(verse).collect()
}

/// `verse_texts`, the Strong's numbers of markers (`<07225>`) counted with those of words.
fn verse_texts_with_markers(text: &ScriptureText) -> Vec<VerseText> {
    let mut with_words = text.clone();
    for span in with_words.spans.iter_mut() {
        if let Attribute::Strongs(number) = &span.attribute {
            span.attribute = Attribute::Word(LexicalData { strongs: vec![number.clone()], ..LexicalData::default() });
        }
    }
    verse_texts(&with_words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn psalm_title_is_its_own_item() {
        let facts = ModuleFacts { source_type: SourceType::Osis, osis_q_to_tick: true };
        let entries = [
            (0, "<title type=\"chapter\">PSALM 3.</title>"),
            (
                1,
                "<div type=\"x-milestone\" subType=\"x-preverse\" sID=\"pv1\"/><title canonical=\"true\" \
                 type=\"psalm\">A Psalm of <w lemma=\"strong:H01732\">David</w>.</title><div type=\"x-milestone\" \
                 subType=\"x-preverse\" eID=\"pv1\"/>LORD, how are they <w lemma=\"strong:H07231\">increased</w>!",
            ),
            (2, "Many there be."),
        ];
        let parsed = parse_chapter(&entries, facts, false).unwrap();
        let items = verse_texts(&parsed.present(&Presentation::words_only()));
        let strongs = |n| vec![StrongsNumber { language: Some(Language::Hebrew), number: n, suffix: None }];
        assert_eq!(
            items,
            vec![
                VerseText {
                    verse: 1,
                    last_verse: None,
                    title: true,
                    text: "A Psalm of David.".into(),
                    strongs: strongs(1732)
                },
                VerseText {
                    verse: 1,
                    last_verse: None,
                    title: false,
                    text: "LORD, how are they increased!".into(),
                    strongs: strongs(7231)
                },
                VerseText { verse: 2, last_verse: None, title: false, text: "Many there be.".into(), strongs: vec![] },
            ]
        );
    }

    #[test]
    fn unplaced_words_strongs_numbers_are_found() {
        let facts = ModuleFacts { source_type: SourceType::Osis, osis_q_to_tick: true };
        let entries =
            [(1, "<w lemma=\"strong:G3588\"/><w lemma=\"strong:G3056\">word</w> <w lemma=\"strong:G3056\"/>said.")];
        let items = search_items(&parse_chapter(&entries, facts, false).unwrap());
        let g = |n| StrongsNumber { language: Some(Language::Greek), number: n, suffix: None };
        assert_eq!(items[0].text, "word said.");
        assert_eq!(items[0].strongs, vec![g(3056), g(3588)]);
    }

    #[test]
    fn shown() {
        let entries = [(0, ""), (1, "a"), (2, " a"), (3, "\t"), (4, "a"), (5, "b")];
        assert_eq!(shown_entries(&entries), vec![(1, "a"), (4, "a"), (5, "b")]);
    }

    #[test]
    fn superscript() {
        let raised = |parsed: &ParsedText| -> Vec<String> {
            let t = &parsed.full;
            t.spans
                .iter()
                .filter(|s| s.attribute == Attribute::Superscript)
                .map(|s| t.substring(s.start, s.length).unwrap())
                .collect()
        };
        let osis = osis::parse("1<hi type=\"super\">st</hi> day", OsisOptions::default());
        assert_eq!(osis.full.text, "1st day");
        assert_eq!(raised(&osis), vec!["st"]);
        let thml = thml::parse("x<sup>2</sup>");
        assert_eq!(raised(&thml), vec!["2"]);
    }

    #[test]
    fn osis_chapter() {
        let facts = ModuleFacts { source_type: SourceType::Osis, osis_q_to_tick: true };
        let entries = [
            (0, "<title>The Creation</title>"),
            (1, "In the <w lemma=\"strong:H07225\">beginning</w> God created<note type=\"x-study\">a note</note>."),
            (2, "And the earth <q who=\"Jesus\">was</q>."),
        ];
        let parsed = parse_chapter(&entries, facts, false).unwrap();
        assert_eq!(
            parsed.full.text,
            "The Creation\n1In the beginning<07225> God created\u{2060}n\u{2060}. 2And the earth \"was\"."
        );
        let words = parsed.present(&Presentation::words_only());
        assert_eq!(words.text, "1In the beginning God created. 2And the earth \"was\".");
        let verses = verse_texts(&words);
        assert_eq!(verses[0].text, "In the beginning God created.");
        assert_eq!(
            verses[0].strongs,
            vec![StrongsNumber { language: Some(Language::Hebrew), number: 7225, suffix: None }]
        );
        assert_eq!(verses[1].text, "And the earth \"was\".");
        let strongs = parsed.present(&Presentation { strongs: true, ..Presentation::default() });
        assert_eq!(
            strongs.text,
            "The Creation\n1In the beginning<07225> God created\u{2060}n\u{2060}. 2And the earth \"was\"."
        );
    }
}
