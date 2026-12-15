// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Greek accents, Hebrew vowel points and Hebrew cantillation taken out of a text, as ScriptureViewer's `TextTransforms`
//! takes them out (a display option: they change which characters are in the text, so `present` applies them, one code
//! point at a time, before any offset is recorded). Each flag says what to **keep**, as the matching SWORD option's "On";
//! a module's conf decides which of them the reader's preferences reach (`TextTransforms::for_module`).

use crate::unicode_tables::GREEK_BASES;

/// What to keep of accents and points. The default keeps everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextTransforms {
    /// Greek accents, breathings, diaeresis and iota subscript.
    pub greek_accents: bool,
    /// Hebrew vowel points.
    pub hebrew_points: bool,
    /// Hebrew cantillation (accent) marks.
    pub hebrew_cantillation: bool,
}

impl Default for TextTransforms {
    fn default() -> Self {
        TextTransforms { greek_accents: true, hebrew_points: true, hebrew_cantillation: true }
    }
}

impl TextTransforms {
    /// The reader's preferences (true: keep) as a module applies them: a mark is taken out only when the preference is
    /// off **and** the module declares the filter (`GlobalOptionFilter=UTF8GreekAccents` and the like), as SWORD does.
    pub fn for_module(
        preferences: TextTransforms,
        declares_greek_accents: bool,
        declares_hebrew_points: bool,
        declares_cantillation: bool,
    ) -> TextTransforms {
        TextTransforms {
            greek_accents: preferences.greek_accents || !declares_greek_accents,
            hebrew_points: preferences.hebrew_points || !declares_hebrew_points,
            hebrew_cantillation: preferences.hebrew_cantillation || !declares_cantillation,
        }
    }

    /// True when nothing is taken out.
    pub fn is_identity(&self) -> bool {
        self.greek_accents && self.hebrew_points && self.hebrew_cantillation
    }

    /// The text with the marks taken out.
    pub fn apply(&self, text: &str) -> String {
        if self.is_identity() {
            return text.to_string();
        }
        let mut result = String::with_capacity(text.len());
        let mut after_greek = false;
        for c in text.chars() {
            let v = c as u32;
            let changed = self.transformed(v, after_greek);
            after_greek = self.greek_state(v, after_greek);
            if let Some(kept) = changed.and_then(char::from_u32) {
                result.push(kept);
            }
        }
        result
    }

    /// What `v` becomes, given whether the code point before it was Greek: itself, another (a precomposed Greek letter's
    /// base), or None when it is taken out.
    pub fn transformed(&self, v: u32, after_greek: bool) -> Option<u32> {
        if (0x0590..=0x05C4).contains(&v) {
            if !self.hebrew_points && is_hebrew_point(v) {
                return None;
            }
            if !self.hebrew_cantillation && is_hebrew_cantillation(v) {
                return None;
            }
        }
        if self.greek_accents {
            return Some(v);
        }
        // marks that only mean "accent" on a Greek letter: a Latin é, or an apostrophe in English text, stays
        if is_combining_accent(v) || v == 0x2019 {
            return if after_greek { None } else { Some(v) };
        }
        if is_standalone_accent(v) {
            return None;
        }
        Some(if is_precomposed_greek(v) { base_letter(v) } else { v })
    }

    /// Whether the code point after `v` follows a Greek letter: unchanged over a Hebrew mark taken out and over accents,
    /// set by any other code point.
    pub fn greek_state(&self, v: u32, after_greek: bool) -> bool {
        if (0x0590..=0x05C4).contains(&v) {
            if !self.hebrew_points && is_hebrew_point(v) {
                return after_greek;
            }
            if !self.hebrew_cantillation && is_hebrew_cantillation(v) {
                return after_greek;
            }
        }
        if self.greek_accents {
            return after_greek;
        }
        if is_combining_accent(v) || v == 0x2019 || is_standalone_accent(v) {
            return after_greek;
        }
        is_greekish(v)
    }
}

/// U+05B0–05BF but the maqaf (U+05BE), which joins words. The shin and sin dots (U+05C1–05C2) stay, as SWORD keeps them.
fn is_hebrew_point(v: u32) -> bool {
    (0x05B0..=0x05BF).contains(&v) && v != 0x05BE
}

/// U+0590–05AF and the nun hafukha (U+05C4).
fn is_hebrew_cantillation(v: u32) -> bool {
    (0x0590..=0x05AF).contains(&v) || v == 0x05C4
}

fn is_greekish(v: u32) -> bool {
    (0x0370..=0x03FF).contains(&v) || (0x1F00..=0x1FFF).contains(&v) || (0x2C80..=0x2CFF).contains(&v)
}

fn is_precomposed_greek(v: u32) -> bool {
    (0x0370..=0x03FF).contains(&v) || (0x1F00..=0x1FFF).contains(&v)
}

/// Grave, acute, circumflex, macron, breve, diaeresis, comma above, reversed comma above, perispomeni, koronis, iota
/// subscript, and the Coptic combining macron halves.
fn is_combining_accent(v: u32) -> bool {
    matches!(
        v,
        0x0300
            | 0x0301
            | 0x0302
            | 0x0304
            | 0x0306
            | 0x0308
            | 0x0313
            | 0x0314
            | 0x0342
            | 0x0343
            | 0x0345
            | 0xFE24
            | 0xFE25
            | 0xFE26
    )
}

/// Spacing characters that are accents and nothing else: psili, koronis, ypogegrammeni, the Coptic morphological divider.
fn is_standalone_accent(v: u32) -> bool {
    v == 0x1FBF || v == 0x1FBD || v == 0x037A || v == 0x2CFF
}

/// A precomposed letter's base where it is a letter and accents only (the generated table); otherwise itself.
fn base_letter(v: u32) -> u32 {
    match GREEK_BASES.binary_search_by_key(&v, |&(letter, _)| letter) {
        Ok(i) => GREEK_BASES[i].1,
        Err(_) => v,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> TextTransforms {
        TextTransforms { greek_accents: false, hebrew_points: false, hebrew_cantillation: false }
    }

    #[test]
    fn greek() {
        assert_eq!(none().apply("Ἐν ἀρχῇ ἦν ὁ λόγος"), "Εν αρχη ην ο λογος");
        // a combining accent after a Latin letter, and an apostrophe in English, stay
        assert_eq!(none().apply("cafe\u{301} don\u{2019}t"), "cafe\u{301} don\u{2019}t");
        // after a Greek letter they go
        assert_eq!(none().apply("α\u{301}\u{2019}"), "α");
        assert_eq!(none().apply("ϓ"), "ϓ");
    }

    #[test]
    fn hebrew() {
        let points = TextTransforms { hebrew_points: false, ..TextTransforms::default() };
        // בְּרֵאשִׁ֖ית: the points go, the cantillation (U+0596) and the shin dot (U+05C1) stay
        assert_eq!(points.apply("בְּרֵאשִׁ֖ית"), "בראשׁ֖ית");
        let cantillation = TextTransforms { hebrew_cantillation: false, ..TextTransforms::default() };
        assert_eq!(cantillation.apply("בְּרֵאשִׁ֖ית"), "בְּרֵאשִׁית");
        assert_eq!(TextTransforms::default().apply("בְּרֵאשִׁ֖ית"), "בְּרֵאשִׁ֖ית");
    }

    #[test]
    fn a_module_applies_only_what_it_declares() {
        let off = none();
        assert!(TextTransforms::for_module(off, false, false, false).is_identity());
        let greek = TextTransforms::for_module(off, true, false, false);
        assert!(!greek.greek_accents && greek.hebrew_points && greek.hebrew_cantillation);
    }
}
