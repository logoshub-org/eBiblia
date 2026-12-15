// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Book names and abbreviations in SWORD's languages (`locales.rs`, generated from SWORD's `locales.d`).
//!
//! A book's name in a locale is SWORD's English name looked up in the locale's names, or the English name when the
//! locale has none for it (as SWORD translates). Its abbreviation is the locale's preferred one, or else SWORD's English
//! abbreviation looked up in the locale's names in the same way ("Ruth" is a name too). Where a locale gives a key twice,
//! the last counts. English is SWORD's own: the tables' names, with no file. Checked against SWORD for every locale and
//! system (`tools/parity_names.sh`).

use crate::locales::LOCALES;
use crate::system::Book;

/// A book's name as it is shown: SWORD's, with a Roman numeral that is a word of its own as a digit, and the Revelation of
/// John as "Revelation" ("III John" is "3 John"; "Ad Corinthios I", "Ad Corinthios 1"). Letters that only end a word are
/// left ("QANUNUN TƏKRARI KİTABI"); Chinese runs a numeral on from its own characters ("列王紀上I Kings").
pub fn display_name(name: &str) -> String {
    let in_word = |c: char| c.is_lowercase() || c.is_uppercase() || c.is_numeric() || matches!(c, '\'' | '’' | '-');
    let mut shown = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(c) = rest.chars().next() {
        let numeral = &rest[..rest.find(|c| !matches!(c, 'I' | 'V')).unwrap_or(rest.len())];
        if numeral.is_empty() {
            shown.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let begins = !shown.chars().next_back().is_some_and(in_word);
        rest = &rest[numeral.len()..];
        let ends = rest.is_empty() || rest.starts_with(' ');
        let digit = match numeral {
            "I" => Some("1"),
            "II" => Some("2"),
            "III" => Some("3"),
            "IV" => Some("4"),
            "V" => Some("5"),
            _ => None,
        };
        shown.push_str(digit.filter(|_| begins && ends).unwrap_or(numeral));
    }
    if shown.ends_with("Revelation of John") {
        shown.truncate(shown.len() - " of John".len());
    }
    shown
}

/// One of SWORD's locales.
#[derive(Debug)]
pub struct Locale {
    /// "de", "pt_BR", "zh_Hans" (SWORD's `Name`).
    pub name: &'static str,
    pub description: &'static str,
    /// SWORD's English name of a book (and a few other words) and the locale's.
    pub text: &'static [(&'static str, &'static str)],
    /// A book's OSIS id and its preferred abbreviation in the locale.
    pub preferred: &'static [(&'static str, &'static str)],
    /// An abbreviation a reader may type, in capitals, and the OSIS id it names; sorted by their bytes.
    pub abbrevs: &'static [(&'static str, &'static str)],
}

/// SWORD's English, which has no file: the tables' own names and abbreviations.
pub static ENGLISH: Locale = Locale { name: "en", description: "English", text: &[], preferred: &[], abbrevs: &[] };

impl Locale {
    /// A locale by its name exactly ("en" is English).
    pub fn named(name: &str) -> Option<&'static Locale> {
        if name == "en" {
            return Some(&ENGLISH);
        }
        LOCALES.iter().find(|l| l.name == name)
    }

    /// The locale for the reader's preferred languages, in order ("fr-CA", "pt-BR", "zh-Hans-AU"), as SwordKit chose it:
    /// the first language SWORD has a locale for, by its whole name or by its shorter forms ("zh_Hans_AU", "zh_Hans",
    /// "zh"); English when none has one.
    pub fn choose<'a>(preferred: impl IntoIterator<Item = &'a str>) -> &'static Locale {
        for language in preferred {
            let mut name = language.replace('-', "_");
            loop {
                if let Some(locale) = Locale::named(&name) {
                    return locale;
                }
                match name.rfind('_') {
                    Some(cut) => name.truncate(cut),
                    None => break,
                }
            }
        }
        &ENGLISH
    }

    /// Text in this locale: the locale's word for SWORD's English one, or the English itself.
    pub fn translate<'a>(&self, english: &'a str) -> &'a str {
        self.text.iter().rfind(|(e, _)| *e == english).map_or(english, |(_, local)| local)
    }

    /// A book's name in this locale ("1. Mose" for Genesis in German).
    pub fn book_name(&self, book: &Book) -> &'static str {
        self.translate(book.name)
    }

    /// A book's preferred abbreviation in this locale ("1Mo"), or SWORD's English one in this locale's words.
    pub fn book_abbrev(&self, book: &Book) -> &'static str {
        self.preferred
            .iter()
            .rfind(|(osis, _)| *osis == book.osis)
            .map_or_else(|| self.translate(book.abbrev), |(_, a)| a)
    }

    /// SWORD's English name for a book's name in this locale ("1. Mose" gives "Genesis"); None when the locale has no
    /// such name.
    pub fn english_name(&self, local: &str) -> Option<&'static str> {
        self.text.iter().rfind(|(_, l)| *l == local).map(|(e, _)| *e)
    }
}

/// Every locale SWORD has, English first.
pub fn locales() -> impl Iterator<Item = &'static Locale> {
    std::iter::once(&ENGLISH).chain(LOCALES.iter())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system;

    #[test]
    fn names_in_a_locale() {
        let kjv = system(None).unwrap();
        let (_, genesis) = kjv.book("Gen").unwrap();
        let de = Locale::named("de").unwrap();
        assert_eq!(de.book_name(genesis), "1. Mose");
        assert_eq!(de.book_abbrev(genesis), "1Mo");
        assert_eq!(de.english_name("1. Mose"), Some("Genesis"));
        assert_eq!(ENGLISH.book_name(genesis), "Genesis");
        let (_, revelation) = kjv.book("Rev").unwrap();
        assert_eq!(ENGLISH.book_name(revelation), "Revelation of John");
    }

    #[test]
    fn names_as_they_are_shown() {
        for (swords, shown) in [
            ("III John", "3 John"),
            ("II Kings", "2 Kings"),
            ("I Samuel", "1 Samuel"),
            ("IV Maccabees", "4 Maccabees"),
            ("V Mózes", "5 Mózes"),
            ("Ad Corinthios II", "Ad Corinthios 2"),
            ("列王紀上I Kings", "列王紀上1 Kings"),
            ("Revelation of John", "Revelation"),
            ("Isaiah", "Isaiah"),
            ("QANUNUN TƏKRARI KİTABI", "QANUNUN TƏKRARI KİTABI"),
            ("KEIEUN NANMWARKI KAN", "KEIEUN NANMWARKI KAN"),
            ("1. Mose", "1. Mose"),
            ("", ""),
        ] {
            assert_eq!(display_name(swords), shown);
            assert_eq!(display_name(shown), shown, "shown already");
        }
    }

    #[test]
    fn choosing_a_locale() {
        assert_eq!(Locale::choose(["fr-CA", "de"]).name, "fr");
        assert_eq!(Locale::choose(["pt-BR"]).name, "pt_BR");
        assert_eq!(Locale::choose(["zh-Hans-AU"]).name, "zh_Hans");
        assert_eq!(Locale::choose(["xx", "de-AT"]).name, "de");
        assert_eq!(Locale::choose(["xx"]).name, "en");
        assert_eq!(Locale::choose([]).name, "en");
    }
}
