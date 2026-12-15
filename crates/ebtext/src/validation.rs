// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The rules a text keeps, as a check a provider can run on what it makes. Reading encoded text or JSON already refuses
//! what cannot be read safely; this finds a text that reads and breaks a rule: a range outside the text or through a
//! character, verses or words that overlap, a verse number away from its verse's start, a block that is not whole lines,
//! a word outside its verse or out of order, a footnote with no note. Ported from ScriptureViewer 0.6.0's `Validation`;
//! offsets here cannot be negative, so its "a negative start or length" cannot arise. Two of its rules are eased so the
//! parsers' own texts keep them: a word may lie outside its verse's ranges in a canonical heading (a psalm's title, whose
//! words are counted in verse 1 but come before it), and a verse's word numbers need only rise, not run 0, 1, 2 … (a
//! reading not shown, such as an OSIS variant, keeps its words' numbers, so the shown words keep theirs).

use crate::model::{Attribute, ScriptureText, WordAnchor};
use std::collections::{HashMap, HashSet};

/// At most this many problems are told.
const LIMIT: usize = 100;

impl ScriptureText {
    /// What in the text breaks the model's rules, a line each, the first 100 at most; empty when it keeps them all. For a
    /// provider to check what it makes: the viewer does not call it, and draws a text that breaks a rule as well as it can.
    pub fn validation_problems(&self) -> Vec<String> {
        let units: Vec<u16> = self.text.encode_utf16().collect();
        let count = units.len();
        let mut problems = Vec::new();
        let mut add = |problem: String| {
            if problems.len() < LIMIT {
                problems.push(problem);
            }
        };
        // whether an offset falls between the two units of a character outside the Basic Multilingual Plane
        let splits_character = |offset: usize| {
            offset > 0
                && offset < count
                && (0xDC00..=0xDFFF).contains(&units[offset])
                && (0xD800..=0xDBFF).contains(&units[offset - 1])
        };
        let range_problem = |start: usize, length: usize| {
            if start + length > count {
                return Some(format!("ends at {}, past the text's {count} UTF-16 units", start + length));
            }
            if splits_character(start) || splits_character(start + length) {
                return Some("splits a character's two UTF-16 units".to_string());
            }
            None
        };

        // spans: in the text, on characters' boundaries; a block covers whole lines; a verse number starts a range of its
        // verse; a footnote names a note
        let mut note_ids = HashSet::new();
        for note in &self.notes {
            if !note_ids.insert(note.id.as_str()) {
                add(format!("note {}: the id is used twice", note.id));
            }
        }
        for (index, span) in self.spans.iter().enumerate() {
            if let Some(problem) = range_problem(span.start, span.length) {
                add(format!("span {index} ({}): {problem}", span.attribute.kind_name()));
            }
            match &span.attribute {
                Attribute::Footnote(id) if !note_ids.contains(id.as_str()) => {
                    add(format!("span {index} (footnote): no note has the id {id}"))
                }
                Attribute::Block(_) => {
                    let end = span.start + span.length;
                    let starts_line = span.start == 0 || span.start > count || units[span.start - 1] == 0x0A;
                    let ends_line = end >= count || units[end] == 0x0A;
                    if !starts_line || !ends_line {
                        add(format!("span {index} (block): does not cover whole lines"));
                    }
                }
                Attribute::VerseNumber(number)
                    if !self.verses.is_empty()
                        && !self.verses.iter().any(|v| v.verse == *number && v.start == span.start) =>
                {
                    add(format!("span {index} (verseNumber {number}): not at the start of a range of verse {number}"))
                }
                _ => {}
            }
        }

        // verses: in the text, in start order, not overlapping; a bridge ends after it starts
        let mut previous_end = 0;
        for (index, verse) in self.verses.iter().enumerate() {
            let name = format!("verse {}", verse.display_number());
            if let Some(problem) = range_problem(verse.start, verse.length) {
                add(format!("{name}: {problem}"));
            }
            if let Some(last) = verse.last_verse.filter(|&l| l <= verse.verse) {
                add(format!("{name}: the bridge's last verse {last} is not after its first"));
            }
            if index > 0 && verse.start < previous_end {
                add(format!(
                    "{name}: starts at {}, inside the verse before it (which ends at {previous_end})",
                    verse.start
                ));
            }
            previous_end = previous_end.max(verse.start + verse.length);
        }

        // words: in the text, in start order, not overlapping, each inside a range of its verse or a canonical heading, and
        // numbered upwards in each verse
        let canonical_headings: Vec<(usize, usize)> = self
            .spans
            .iter()
            .filter(|s| matches!(s.attribute, Attribute::Block(role) if role.is_canonical() && role.is_heading()))
            .map(|s| (s.start, s.start + s.length))
            .collect();
        let mut previous_end = 0;
        let mut last_index: HashMap<u32, usize> = HashMap::new();
        for (index, word) in self.words.iter().enumerate() {
            let name = format!("word {} of verse {}", word.index, word.verse);
            if let Some(problem) = range_problem(word.start, word.length) {
                add(format!("{name}: {problem}"));
            }
            if let Some(last) = last_index.get(&word.verse).filter(|&&last| word.index <= last) {
                add(format!("{name}: not after word {last} of the verse, numbering its words upwards"));
            }
            last_index.insert(word.verse, word.index);
            if index > 0 && word.start < previous_end {
                add(format!(
                    "{name}: starts at {}, inside the word before it (which ends at {previous_end})",
                    word.start
                ));
            }
            previous_end = previous_end.max(word.start + word.length);
            let end = word.start + word.length;
            let in_canonical_heading =
                canonical_headings.iter().any(|&(start, stop)| word.start >= start && end <= stop);
            if !self.verses.is_empty() && !in_canonical_heading && !self.is_inside_verse(word) {
                add(format!("{name}: at {}, not inside a range of verse {}", word.start, word.verse));
            }
        }
        problems
    }

    /// Whether a word lies inside one of the ranges that hold its verse.
    fn is_inside_verse(&self, word: &WordAnchor) -> bool {
        self.verses
            .iter()
            .filter(|v| v.contains(word.verse))
            .any(|v| word.start >= v.start && word.start + word.length <= v.start + v.length)
    }
}
