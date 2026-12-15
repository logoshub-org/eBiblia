// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The study resolver: what a tap in a text leads to (a Strong's number, a morphology code, a word, a note, a
//! cross-reference, a reference, a dictionary's link, a web address), and what a commentary says on a verse, found in the
//! installed modules and USFM Bibles. The app gives the tap and its settings (the Bible references are read in, the
//! lexicons the reader chose, its own words for the messages); the answer is a title and a text to show, or a link to
//! open. Ported from PocketSword's `EBStudyResolver` (iOS) and `StudyResolver` (Android).

use ebtext::tap::kind;
use ebtext::{
    Attribute, DetailContent, DetailSection, Language, LexicalData, MorphologyCode, Scheme, ScriptureText, Span,
    StrongsNumber, TapTarget,
};
use ebversification::Locale;
use serde::Deserialize;
use serde_json::{json, Value};
use std::ffi::c_char;

use crate::library::{EbLibrary, Work};
use crate::read::passage;
use crate::study::find_lexicon;
use crate::text::{commentary_verse_text, shown_entry_text};
use crate::versification::{locale, verse_names, with_books};
use crate::{answer, handle, json_arg, text, EbBuffer, Failure};

/// The most verses of a passage an answer shows.
pub const MOST_VERSES: usize = 40;

/// What the app gives with a tap: all of it may be left out.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct Settings {
    /// The Bible the reader has open: references are read in it.
    bible: Option<String>,
    /// The locale references are named in; none: English.
    locale: Option<String>,
    /// The lexicons the reader chose, best first, for each kind; the usual ones follow.
    lexicons: Lexicons,
    /// Whether a Strong's number's entry ends with a link that searches the Bible for it.
    search_link: Option<bool>,
    /// Whether a reference opens the Bible there (a reading plan's) instead of showing its verses.
    opens_bible: bool,
    words: Words,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct Lexicons {
    strongs_greek: Vec<String>,
    strongs_hebrew: Vec<String>,
    morphology_greek: Vec<String>,
    morphology_hebrew: Vec<String>,
}

/// The kinds of lexicon, and the modules the apps have always looked in first after the reader's choice.
#[derive(Clone, Copy)]
enum LexiconKind {
    StrongsGreek,
    StrongsHebrew,
    MorphologyGreek,
    MorphologyHebrew,
}

impl Lexicons {
    fn preferred(&self, kind: LexiconKind) -> Vec<String> {
        let (chosen, usual): (&[String], &[&str]) = match kind {
            LexiconKind::StrongsGreek => {
                (&self.strongs_greek, &["StrongsRealGreek", "StrongsGreek", "ChisStrongsGreek"])
            }
            LexiconKind::StrongsHebrew => {
                (&self.strongs_hebrew, &["StrongsRealHebrew", "StrongsHebrew", "ChitStrongsHebrew"])
            }
            LexiconKind::MorphologyGreek => (&self.morphology_greek, &["Robinson", "robinson"]),
            LexiconKind::MorphologyHebrew => (&self.morphology_hebrew, &[]),
        };
        chosen.iter().cloned().chain(usual.iter().map(|s| s.to_string())).collect()
    }
}

/// The resolver's words, in English unless the app gives its own. `{entry}`, `{lexicons}` and `{module}` stand for what
/// they name.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct Words {
    find_all_occurrences: String,
    no_greek_strongs_lexicon: String,
    no_hebrew_strongs_lexicon: String,
    no_greek_morphology_lexicon: String,
    no_hebrew_morphology_lexicon: String,
    /// For a code no kind of module explains (Strong's tense numbers).
    morphology_not_explained: String,
    /// An entry the installed lexicons, or a dictionary, have not.
    not_in: String,
    not_installed: String,
    no_commentary: String,
}

impl Default for Words {
    fn default() -> Words {
        Words {
            find_all_occurrences: "Find all occurrences".into(),
            no_greek_strongs_lexicon: "No Greek Strong's lexicon is installed.".into(),
            no_hebrew_strongs_lexicon: "No Hebrew Strong's lexicon is installed.".into(),
            no_greek_morphology_lexicon: "No Greek morphology lexicon is installed.".into(),
            no_hebrew_morphology_lexicon: "No Hebrew morphology lexicon is installed.".into(),
            morphology_not_explained: "No installed lexicon explains this code.".into(),
            not_in: "{entry} is not in {lexicons}.".into(),
            not_installed: "{module} is not installed.".into(),
            no_commentary: "No commentary on this verse.".into(),
        }
    }
}

/// What a tap leads to: a title and a text to show, or a link to open.
pub(crate) struct Answer {
    title: String,
    text: Option<ScriptureText>,
    link: Option<String>,
}

impl Answer {
    fn shown(title: impl Into<String>, text: ScriptureText) -> Answer {
        Answer { title: title.into(), text: Some(text), link: None }
    }

    fn message(title: impl Into<String>, words: impl Into<String>) -> Answer {
        Answer::shown(title, ScriptureText { text: words.into(), ..ScriptureText::default() })
    }

    fn link(target: String) -> Answer {
        Answer { title: String::new(), text: None, link: Some(target) }
    }

    fn json(&self) -> Value {
        let text =
            self.text.as_ref().map(|t| serde_json::from_str::<Value>(&t.to_json()).expect("the text's own JSON"));
        json!({ "title": self.title, "text": text, "link": self.link })
    }
}

/// One verse of a passage: its reference as it is shown ("John 3:16") and its words.
struct PassageVerse {
    reference: String,
    words: String,
}

/// The app's link to a place in the Bible: `bible:///John%203:16`, everything but letters, digits, `-._~:` escaped.
pub fn bible_link(reference: &str) -> String {
    let mut link = String::from("bible:///");
    for byte in reference.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~:".contains(&byte) {
            link.push(byte as char);
        } else {
            link += &format!("%{byte:02X}");
        }
    }
    link
}

fn utf16(text: &str) -> usize {
    text.encode_utf16().count()
}

struct Resolver<'a> {
    library: &'a EbLibrary,
    settings: Settings,
    locale: &'static Locale,
}

impl<'a> Resolver<'a> {
    fn new(library: &'a EbLibrary, settings: Settings) -> Resolver<'a> {
        let locale = locale(settings.locale.as_deref());
        Resolver { library, settings, locale }
    }

    fn installed(&self, name: &str) -> bool {
        self.library.work(name).is_ok()
    }

    /// A Bible's name as the reader's button shows it: a USFM Bible's short name ("KJV2006" for "eng-kjv2006").
    fn shown_name(&self, name: &str) -> String {
        match self.library.work(name) {
            Ok(Work::Usfm(bible)) => bible.record.short_name(),
            _ => name.to_string(),
        }
    }

    fn answer(&self, target: &TapTarget) -> Option<Answer> {
        match target.kind.as_str() {
            kind::STRONGS => self.strongs_tapped(target),
            kind::MORPH => self.morphology_tapped(target),
            kind::WORD => self.word(target),
            kind::FOOTNOTE => self.note(target),
            kind::CROSS_REFERENCE => {
                let attributes = &target.attributes;
                let references = attributes.get("references").or(attributes.get("text")).map_or("", String::as_str);
                self.passage_answer("", references, self.settings.bible.as_deref(), target)
            }
            kind::ENTRY => self.entry(target),
            kind::SCRIPTURE => self.scripture(target),
            kind::LINK => {
                let scheme = target.key.split_once(':').map(|(scheme, _)| scheme.to_lowercase());
                let opened = scheme.is_some_and(|s| ["http", "https", "search", "bible"].contains(&s.as_str()));
                opened.then(|| Answer::link(target.key.clone()))
            }
            _ => None,
        }
    }

    // ---- Strong's numbers and morphology codes

    /// A tap on a Strong's number: the text's own number, or for a target made by hand its key ("H7225", "07225" with
    /// the language in the attributes).
    fn strongs_tapped(&self, target: &TapTarget) -> Option<Answer> {
        let mut number = target.strongs.clone().or_else(|| StrongsNumber::parse(&target.key))?;
        if number.language.is_none() {
            number.language = match target.attributes.get("language").map(String::as_str) {
                Some("Hebrew") => Some(Language::Hebrew),
                Some("Greek") => Some(Language::Greek),
                _ => None,
            };
        }
        self.strongs(&number)
    }

    fn strongs(&self, number: &StrongsNumber) -> Option<Answer> {
        let words = &self.settings.words;
        let (kind, none) = match number.language {
            Some(Language::Hebrew) => (LexiconKind::StrongsHebrew, &words.no_hebrew_strongs_lexicon),
            _ => (LexiconKind::StrongsGreek, &words.no_greek_strongs_lexicon),
        };
        self.lexicon(&number.token(), kind, none, true)
    }

    /// A tap on a morphology code: the text's own code, or for a target made by hand its token in the key.
    fn morphology_tapped(&self, target: &TapTarget) -> Option<Answer> {
        let code = target.morphology.clone().or_else(|| MorphologyCode::parse(&target.key))?;
        self.morphology(&code)
    }

    fn morphology(&self, code: &MorphologyCode) -> Option<Answer> {
        let words = &self.settings.words;
        let (kind, none) = match code.scheme {
            Scheme::Oshm => (LexiconKind::MorphologyHebrew, &words.no_hebrew_morphology_lexicon),
            _ => (LexiconKind::MorphologyGreek, &words.no_greek_morphology_lexicon),
        };
        self.lexicon(&code.token(), kind, none, false)
    }

    /// What the installed lexicons say of a number or code: `none` when no lexicon of its kind is installed, and which
    /// were looked in when none has it. `searchable`: its entry ends with a link that searches the Bible for it.
    fn lexicon(&self, token: &str, kind: LexiconKind, none: &str, searchable: bool) -> Option<Answer> {
        let found = find_lexicon(self.library, token, &self.settings.lexicons.preferred(kind))?;
        let words = &self.settings.words;
        if found.feature.is_none() {
            return Some(Answer::message(found.title, words.morphology_not_explained.clone()));
        }
        if found.modules.is_empty() {
            return Some(Answer::message(found.title, none));
        }
        let entry = match (&found.module, &found.key) {
            (Some(module), Some(key)) => shown_entry_text(self.library, module, key, 0).ok(),
            _ => None,
        };
        let Some(entry) = entry else {
            let message =
                words.not_in.replace("{entry}", &found.title).replace("{lexicons}", &found.modules.join(", "));
            return Some(Answer::message(found.title, message));
        };
        let text = if searchable && self.settings.search_link.unwrap_or(true) {
            with_link(entry, &words.find_all_occurrences, &format!("search://{}", found.title))
        } else {
            entry
        };
        Some(Answer::shown(found.title, text))
    }

    /// A tap on a word with lexical data: each of its Strong's numbers as a tap on the number would be answered, then each
    /// of its codes, one text with each titled by its number or code.
    fn word(&self, target: &TapTarget) -> Option<Answer> {
        let data = target.lexical_data.clone().unwrap_or_else(|| {
            let attribute = |name: &str| target.attributes.get(name).map(String::as_str);
            LexicalData::parse(attribute("lemma"), attribute("morph"))
        });
        let parts: Vec<Answer> = data
            .strongs
            .iter()
            .filter_map(|number| self.strongs(number))
            .chain(data.morphology.iter().filter_map(|code| self.morphology(code)))
            .collect();
        let sections: Vec<DetailSection> = parts
            .iter()
            .filter_map(|part| part.text.clone().map(|text| DetailSection { title: Some(part.title.clone()), text }))
            .collect();
        if sections.is_empty() {
            return None;
        }
        let title = parts.iter().map(|p| p.title.as_str()).collect::<Vec<_>>().join(" · ");
        let text = DetailContent { title: title.clone(), sections }.combined();
        Some(Answer::shown(title, text))
    }

    // ---- Notes and references

    /// The verse a tap is in ("Judg.6.17"), where a reference in its note is written; None in a text that is no chapter.
    fn place(target: &TapTarget) -> Option<String> {
        let passage = target.context.passage.as_ref()?;
        Some(format!("{}.{}.{}", passage.book, passage.chapter?, target.context.verse.unwrap_or(1)))
    }

    fn verses(&self, reference: &str, module: Option<&str>, target: &TapTarget, limit: usize) -> Vec<PassageVerse> {
        let Some(module) = module.filter(|_| !reference.is_empty()) else { return Vec::new() };
        let place = Self::place(target);
        let found = passage(self.library, module, reference, place.as_deref(), limit, self.locale).unwrap_or_default();
        found
            .iter()
            .map(|v| PassageVerse {
                reference: v["verse"]["text"].as_str().unwrap_or_default().to_string(),
                words: v["text"].as_str().unwrap_or_default().trim().to_string(),
            })
            .collect()
    }

    /// A footnote's words, and under them the verses its own references name (a USFM Bible's `\ref`).
    fn note(&self, target: &TapTarget) -> Option<Answer> {
        let words = target.attributes.get("text").filter(|w| !w.is_empty())?;
        let references = target.attributes.get("references").map_or("", String::as_str);
        let verses = self.verses(references, self.settings.bible.as_deref(), target, MOST_VERSES);
        let mut text = ScriptureText { text: words.clone(), ..ScriptureText::default() };
        if !verses.is_empty() {
            text.text.push('\n');
            listing(&verses, &mut text);
        }
        Some(Answer::shown("", text))
    }

    fn scripture(&self, target: &TapTarget) -> Option<Answer> {
        let bible = self.settings.bible.as_deref();
        if self.settings.opens_bible {
            // the Bible's own name for the first verse, so that the Bible reads it as it reads its own
            let first = self.verses(&target.key, bible, target, 1).into_iter().next();
            return Some(Answer::link(bible_link(first.as_ref().map_or(&target.key, |v| &v.reference))));
        }
        // an OSIS work prefix ("Bible:") names a kind of work, not an installed module
        let work = target.attributes.get("work").map(String::as_str).filter(|w| !w.is_empty() && self.installed(w));
        self.passage_answer(&target.key, &target.key, work.or(bible), target)
    }

    fn passage_answer(
        &self,
        title: &str,
        references: &str,
        module: Option<&str>,
        target: &TapTarget,
    ) -> Option<Answer> {
        let verses = self.verses(references, module, target, MOST_VERSES);
        let module = module.filter(|_| !verses.is_empty())?;
        let mut text = ScriptureText::default();
        listing(&verses, &mut text);
        let title = if title.is_empty() { self.shown_name(module) } else { title.to_string() };
        Some(Answer::shown(title, text))
    }

    /// A link to a dictionary's entry: the entry, or why there is none.
    fn entry(&self, target: &TapTarget) -> Option<Answer> {
        let work = target.attributes.get("work").filter(|w| !w.is_empty())?;
        let words = &self.settings.words;
        if !self.installed(work) {
            return Some(Answer::message(&target.key, words.not_installed.replace("{module}", work)));
        }
        Some(match shown_entry_text(self.library, work, &target.key, 0) {
            Ok(text) => Answer::shown(&target.key, text),
            Err(_) => {
                Answer::message(&target.key, words.not_in.replace("{entry}", &target.key).replace("{lexicons}", work))
            }
        })
    }

    // ---- A verse's commentary

    /// What a commentary says on one verse, titled "MHC Genesis 1:3"; a verse it is silent on says so. None when the
    /// module is not installed or has no such book.
    fn commentary(&self, module: &str, book: &str, chapter: u32, verse: u32) -> Option<Answer> {
        let shown = with_books(self.library, module, |books| {
            let at = books.iter().position(|b| b.osis == book).ok_or_else(|| Failure::not_found(book.to_string()))?;
            let place = ebversification::Verse { book: at, chapter: chapter as u16, verse: verse as u16 };
            Ok(verse_names(&books[at], &place, None, self.locale)[0].clone())
        })
        .ok()?;
        let title = format!("{module} {shown}");
        let found = commentary_verse_text(self.library, module, book, chapter as i32, verse as i32, 0);
        Some(match found {
            Ok(text) => Answer::shown(title, text),
            Err(_) => Answer::message(title, self.settings.words.no_commentary.clone()),
        })
    }
}

/// Each verse on a line of its own after what `text` holds, its reference a link to it.
fn listing(verses: &[PassageVerse], text: &mut ScriptureText) {
    for verse in verses {
        if !text.text.is_empty() {
            text.text.push('\n');
        }
        let start = utf16(&text.text);
        text.spans.push(Span {
            start,
            length: utf16(&verse.reference),
            attribute: Attribute::Link(bible_link(&verse.reference)),
        });
        text.text += &format!("{}: {}", verse.reference, verse.words);
    }
}

/// `text` with a link on a line of its own after a blank one.
fn with_link(mut text: ScriptureText, label: &str, target: &str) -> ScriptureText {
    let start = text.utf16_length() + 2;
    text.text += "\n\n";
    text.text += label;
    text.spans.push(Span { start, length: utf16(label), attribute: Attribute::Link(target.to_string()) });
    text
}

unsafe fn settings(settings: *const c_char) -> Result<Settings, Failure> {
    if settings.is_null() {
        Ok(Settings::default())
    } else {
        json_arg(settings, "settings")
    }
}

/// What a tap leads to: `{"title", "text" (in the form eb_text_json gives, or null), "link" (or null)}`, or null when
/// there is nothing to show or open.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `target` a C string, `settings` null or one; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_study(
    library: *const EbLibrary,
    target: *const c_char,
    settings: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let target: Value = json_arg(target, "tap target")?;
        let target = ebtext::json::read_tap_target(&target)
            .map_err(|e| Failure::argument(format!("the tap target does not read: {e:?}")))?;
        let resolver = Resolver::new(library, self::settings(settings)?);
        Ok(resolver.answer(&target).map_or(Value::Null, |a| a.json()))
    })
}

/// What a commentary says on one verse, as `eb_library_study` answers: null when the module is not installed.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `book` C strings, `settings` null or one; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_study_commentary(
    library: *const EbLibrary,
    name: *const c_char,
    book: *const c_char,
    chapter: i32,
    verse: i32,
    settings: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let (name, book) = (text(name, "module name")?, text(book, "book")?);
        let number = |n: i32, what: &str| u32::try_from(n).map_err(|_| Failure::argument(format!("no {what} {n}")));
        let (chapter, verse) = (number(chapter, "chapter")?, number(verse, "verse")?);
        let resolver = Resolver::new(library, self::settings(settings)?);
        Ok(resolver.commentary(name, book, chapter, verse).map_or(Value::Null, |a| a.json()))
    })
}

#[cfg(test)]
mod tests {
    use super::bible_link;

    #[test]
    fn the_bible_link_keeps_what_a_reference_is_written_with() {
        assert_eq!(bible_link("1 John 3:16"), "bible:///1%20John%203:16");
        assert_eq!(bible_link("Gen.1.1-3"), "bible:///Gen.1.1-3");
        assert_eq!(bible_link("1. Mose 3"), "bible:///1.%20Mose%203");
        assert_eq!(bible_link("Jean 3:16 é"), "bible:///Jean%203:16%20%C3%A9");
    }
}
