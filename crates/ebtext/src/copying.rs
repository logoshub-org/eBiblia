// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What a reader gets when they copy: the words, not the machinery. The text on screen carries things that mean nothing
//! on a clipboard: footnote and cross-reference letters, Strong's and morphology markers, and U+2060 word joiners that
//! keep a note's letter on its word. Copying leaves those out, keeps verse numbers as plain numbers set apart by a space
//! ("1 In the beginning … 2 And the earth"), and says which verses the text came from and whether it takes in a verse
//! number, so the host can add a reference line (the viewers add one only to text with a verse number). Ported from
//! ScriptureViewer 0.6.0's `CopyText`.

use crate::model::{Attribute, ScriptureText};
use std::collections::HashSet;
use std::ops::RangeInclusive;

/// Text as copied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopiedText {
    pub text: String,
    /// The first and last verse the copied text touches; None for text with no verses (a dictionary's entry).
    pub verses: Option<RangeInclusive<u32>>,
    /// Whether the range takes in a verse number, or part of one: the viewers put the reference line above such text only.
    pub takes_in_verse_number: bool,
}

impl ScriptureText {
    /// The text of a UTF-16 range, as copied. The range is clipped to the text; one with nothing in it copies as nothing.
    pub fn copied_range(&self, start: i64, length: i64) -> CopiedText {
        let units: Vec<u16> = self.text.encode_utf16().collect();
        let count = units.len() as i64;
        let lower = start.min(count).max(0);
        let upper = start.saturating_add(length).min(count).max(lower);
        if lower >= upper {
            return CopiedText { text: String::new(), verses: None, takes_in_verse_number: false };
        }
        let (lower, upper) = (lower as usize, upper as usize);

        // the markers in the range: footnote, Strong's and morphology markers are left out, and a verse number is set
        // apart by spaces
        let mut dropped = vec![false; upper - lower];
        let (mut number_starts, mut number_ends) = (HashSet::new(), HashSet::new());
        for span in self.spans.iter().take_while(|s| s.start < upper) {
            let end = (span.start + span.length).min(units.len());
            if span.start >= end || end <= lower {
                continue;
            }
            match span.attribute {
                Attribute::Footnote(_) | Attribute::Strongs(_) | Attribute::Morph(_) => {
                    for d in &mut dropped[span.start.max(lower) - lower..end.min(upper) - lower] {
                        *d = true;
                    }
                }
                Attribute::VerseNumber(_) => {
                    number_starts.insert(span.start);
                    number_ends.insert(end);
                }
                _ => {}
            }
        }

        let mut out: Vec<u16> = Vec::with_capacity(upper - lower);
        let ends_in_space = |out: &Vec<u16>| out.last().is_none_or(|&u| u == 0x20 || u == 0x0A);
        for i in lower..upper {
            let unit = units[i];
            if number_ends.contains(&i) && !dropped[i - lower] && unit != 0x20 && unit != 0x0A && !ends_in_space(&out) {
                out.push(0x20);
            }
            if dropped[i - lower] || unit == 0x2060 {
                continue;
            }
            if number_starts.contains(&i) && !ends_in_space(&out) {
                out.push(0x20);
            }
            out.push(unit);
        }

        // one space between words, none at the ends of a line; no empty line at either end
        let joined = String::from_utf16_lossy(&out);
        let lines: Vec<String> = joined
            .split('\n')
            .map(|line| line.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "))
            .collect();
        let first = lines.iter().position(|l| !l.is_empty()).unwrap_or(lines.len());
        let last = lines.iter().rposition(|l| !l.is_empty()).map_or(first, |l| l + 1);
        let text = lines[first..last].join("\n");

        let touched = self.verses.iter().filter(|v| v.length > 0 && v.start < upper && v.start + v.length > lower);
        let verses =
            touched.clone().map(|v| v.verse).min().zip(touched.map(|v| v.end_verse()).max()).map(|(a, b)| a..=b);
        CopiedText { text, verses, takes_in_verse_number: !number_starts.is_empty() }
    }

    /// One whole verse, as copied; None when the text has no such verse. A verse of a bridge copies the bridge; a verse in
    /// parts (14a, 14b) copies from its first part to the end of its last.
    pub fn copied_verse(&self, verse: u32) -> Option<CopiedText> {
        let mut parts = self.verses.iter().filter(|v| v.contains(verse));
        let first = parts.next()?;
        let last = parts.next_back().unwrap_or(first);
        Some(self.copied_range(first.start as i64, (last.start + last.length) as i64 - first.start as i64))
    }
}
