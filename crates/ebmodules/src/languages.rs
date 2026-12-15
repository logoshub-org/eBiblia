// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Language codes: one spelling for each language, and its name in English. A module's conf writes BCP 47 ("en", "grc",
//! "zh-Hans"), eBible.org ISO 639-3 ("eng", "deu"); the names are for the codes a phone's system cannot name.
//!
//! The table, `languages.tsv`, is IANA's language subtag registry (`tools/make_languages.py`).

use std::collections::HashMap;
use std::sync::OnceLock;

/// A language, script or region, by its subtag.
struct Subtag {
    name: &'static str,
    /// The subtag to write in its place ("de" for "deu", "he" for "iw").
    now: Option<&'static str>,
}

fn subtags() -> &'static HashMap<&'static str, Subtag> {
    static SUBTAGS: OnceLock<HashMap<&'static str, Subtag>> = OnceLock::new();
    SUBTAGS.get_or_init(|| {
        let rows = include_str!("languages.tsv").lines().filter(|l| !l.starts_with('#'));
        rows.map(|row| {
            let mut fields = row.split('\t');
            let (subtag, name) = (fields.next().unwrap_or(""), fields.next().unwrap_or(""));
            (subtag, Subtag { name, now: fields.next() })
        })
        .collect()
    })
}

/// A code's language, script and region, each as the registry writes it. None when it begins with no language we know.
fn parts(code: &str) -> Option<[Option<&'static str>; 3]> {
    let known = |subtag: &str| {
        let (&subtag, found) = subtags().get_key_value(subtag)?;
        Some(found.now.unwrap_or(subtag))
    };
    let mut written = code.trim().split(['-', '_']);
    let language = written
        .next()
        .filter(|l| matches!(l.len(), 2 | 3) && l.bytes().all(|b| b.is_ascii_alphabetic()))
        .and_then(|l| known(&l.to_ascii_lowercase()))?;
    let (mut script, mut region) = (None, None);
    for part in written {
        if part.len() == 4 && part.is_ascii() && script.is_none() {
            script = known(&(part[..1].to_ascii_uppercase() + &part[1..].to_ascii_lowercase()));
        } else if region.is_none() && part.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
            // in capitals, as regions are written: "cop-sa" is Sahidic Coptic, not Saudi Arabia's
            region = known(part);
        }
    }
    Some([Some(language), script, region])
}

/// The code as eBiblia writes it, the same for every spelling of it: "de" for "deu", "ger" and "DE"; "sr-Latn" for
/// "srp_latn"; "he" for "iw". A code of no language we know is given back as it is.
pub fn canonical(code: &str) -> String {
    match parts(code) {
        Some(parts) => parts.into_iter().flatten().collect::<Vec<_>>().join("-"),
        None => code.trim().to_string(),
    }
}

/// A code's name in English: "German", "Serbian (Cyrillic)", "Portuguese (Brazil)". None for a code of no language we
/// know.
pub fn name(code: &str) -> Option<String> {
    let named = |subtag: &str| subtags()[subtag].name;
    let [language, script, region] = parts(code)?;
    let of: Vec<&str> = [script, region].into_iter().flatten().map(named).collect();
    let language = named(language?);
    Some(if of.is_empty() { language.to_string() } else { format!("{language} ({})", of.join(", ")) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_code_for_a_language() {
        for (written, code) in [
            ("en", "en"),
            ("eng", "en"),
            ("DEU", "de"),
            ("ger", "de"),
            ("iw", "he"),
            ("grc", "grc"),
            ("hbo", "hbo"),
            (" srp_latn ", "sr-Latn"),
            ("zh-Hant", "zh-Hant"),
            ("pt_BR", "pt-BR"),
            ("es-419", "es-419"),
            ("sr-Cyrl-RS", "sr-Cyrl-RS"),
            ("cop-sa", "cop"),
            ("ajp", "ajp"),
            ("", ""),
            ("xyzzy", "xyzzy"),
            ("Cyrl", "Cyrl"),
        ] {
            assert_eq!(canonical(written), code, "{written}");
            assert_eq!(canonical(code), code, "{code} again");
        }
    }

    #[test]
    fn names() {
        for (code, expected) in [
            ("deu", "German"),
            ("aae", "Arbëreshë Albanian"),
            ("srp-Cyrl", "Serbian (Cyrillic)"),
            ("uzb-Latn", "Uzbek (Latin)"),
            ("srp-Arab", "Serbian (Arabic)"),
            ("zh-Hans", "Chinese (Simplified)"),
            ("sr-Cyrl-RS", "Serbian (Cyrillic, Serbia)"),
            ("swh", "Swahili"),
        ] {
            assert_eq!(name(code).as_deref(), Some(expected), "{code}");
        }
        for unknown in ["", "-Cyrl", "xx", "xyzzy", "Latn", "419", "é", "日本"] {
            assert_eq!(name(unknown), None, "{unknown}");
        }
    }

    /// Each subtag's replacement is itself one, replaced by nothing.
    #[test]
    fn the_table_is_whole() {
        assert!(subtags().len() > 8900);
        for (subtag, row) in subtags() {
            assert!(!row.name.is_empty(), "{subtag}");
            assert!(row.now.is_none_or(|now| subtags()[now].now.is_none()), "{subtag}");
        }
    }
}
