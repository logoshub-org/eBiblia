// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A parsed text presented for a set of the reader's options (ScriptureViewer's `ParsedText.present`): the gated parts
//! that are off are cut, the spaces and line ends either side of a cut are settled as a parse with that option off would
//! have written them, red letter is dropped when off, a verse starts on its own line when asked, accents and points are
//! taken out when asked (`TextTransforms`), and every offset is mapped.

use crate::model::{Attribute, Gate, GateKind, ParsedText, ScriptureText, Span, VerseRange, WordAnchor};
use crate::transforms::TextTransforms;
use std::collections::HashSet;

/// The reader's options `present` applies. The default is the viewers': headings and notes shown, no markers, red letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Presentation {
    pub headings: bool,
    pub footnotes: bool,
    pub cross_references: bool,
    pub strongs: bool,
    pub morphology: bool,
    pub red_letter: bool,
    pub verse_per_line: bool,
    /// What to keep of accents and points; the default keeps everything.
    pub transforms: TextTransforms,
}

impl Default for Presentation {
    fn default() -> Self {
        Presentation {
            headings: true,
            footnotes: true,
            cross_references: true,
            strongs: false,
            morphology: false,
            red_letter: true,
            verse_per_line: false,
            transforms: TextTransforms::default(),
        }
    }
}

/// The reader's options as one bit set: the C interface's `EB_OPTION_*` (the library's `eb_library_text` and the others,
/// which give these values those names). What to show, and what to keep of accents and points; ScriptureViewer's
/// `ScriptureDisplayOptions`.
pub mod option {
    pub const HEADINGS: u32 = 1 << 0;
    pub const FOOTNOTES: u32 = 1 << 1;
    pub const CROSS_REFERENCES: u32 = 1 << 2;
    pub const STRONGS: u32 = 1 << 3;
    pub const MORPHOLOGY: u32 = 1 << 4;
    pub const RED_LETTER: u32 = 1 << 5;
    pub const VERSE_PER_LINE: u32 = 1 << 6;
    /// Keep Greek accents.
    pub const GREEK_ACCENTS: u32 = 1 << 7;
    /// Keep Hebrew vowel points.
    pub const HEBREW_POINTS: u32 = 1 << 8;
    /// Keep Hebrew cantillation.
    pub const CANTILLATION: u32 = 1 << 9;
}

impl Presentation {
    /// The reader's options (`option`'s bits) as a presentation, for a text that declares the marks in `declares`
    /// (Greek accents, Hebrew points, cantillation: a module's conf's filters; a USFM Bible declares all three, so the
    /// choice reaches it as it is): a mark is taken out only where it is declared and the options do not keep it.
    pub fn for_options(options: u32, declares: [bool; 3]) -> Presentation {
        let on = |bit: u32| options & bit != 0;
        let preferences = TextTransforms {
            greek_accents: on(option::GREEK_ACCENTS),
            hebrew_points: on(option::HEBREW_POINTS),
            hebrew_cantillation: on(option::CANTILLATION),
        };
        Presentation {
            headings: on(option::HEADINGS),
            footnotes: on(option::FOOTNOTES),
            cross_references: on(option::CROSS_REFERENCES),
            strongs: on(option::STRONGS),
            morphology: on(option::MORPHOLOGY),
            red_letter: on(option::RED_LETTER),
            verse_per_line: on(option::VERSE_PER_LINE),
            transforms: TextTransforms::for_module(preferences, declares[0], declares[1], declares[2]),
        }
    }

    /// The words of the text alone: no headings, notes or markers (what ScriptureViewer's search index reads).
    pub fn words_only() -> Presentation {
        Presentation { headings: false, footnotes: false, cross_references: false, ..Presentation::default() }
    }

    /// Whether a gate of `kind` is shown.
    pub fn shows(&self, kind: GateKind) -> bool {
        match kind {
            GateKind::Heading => self.headings,
            GateKind::StrongsMarker => self.strongs,
            GateKind::MorphMarker => self.morphology,
            GateKind::FootnoteMarker => self.footnotes,
            GateKind::CrossReferenceMarker => self.cross_references,
            GateKind::WithoutHeadings => !self.headings,
            GateKind::WithoutFootnotes => !self.footnotes,
            GateKind::WithoutCrossReferences => !self.cross_references,
        }
    }
}

fn is_marker(kind: GateKind) -> bool {
    kind == GateKind::StrongsMarker || kind == GateKind::MorphMarker
}

const LF: u16 = 0x0A;
const SPACE: u16 = 0x20;

impl ParsedText {
    /// The same text with each verse on its own line whatever the reader chooses (a commentary that always shows it so).
    pub fn with_verses_on_their_own_lines(mut self) -> ParsedText {
        if self.verse_breaks.is_empty() {
            return self;
        }
        let mut units: Vec<u16> = self.full.text.encode_utf16().collect();
        for &offset in &self.verse_breaks {
            if offset < units.len() && units[offset] == SPACE {
                units[offset] = LF;
            }
        }
        self.full.text = String::from_utf16_lossy(&units);
        self.verse_breaks.clear();
        self
    }

    /// The text a viewer draws for `options`.
    pub fn present(&self, options: &Presentation) -> ScriptureText {
        let units: Vec<u16> = self.full.text.encode_utf16().collect();
        let count = units.len();

        let mut removed = vec![false; count];
        let mut any_removed = false;
        for gate in self.gates.iter().filter(|g| !options.shows(g.kind)) {
            let end = count.min(gate.start + gate.length);
            for r in removed.iter_mut().take(end).skip(gate.start) {
                *r = true;
            }
            if end > gate.start {
                any_removed = true;
            }
        }
        let mut line_break_at = vec![false; if options.verse_per_line { count } else { 0 }];
        if options.verse_per_line {
            for &offset in &self.verse_breaks {
                if offset < count && units[offset] == SPACE {
                    line_break_at[offset] = true;
                }
            }
        }
        let transforms = options.transforms;
        let markers_shown = self.gates.iter().any(|g| options.shows(g.kind) && is_marker(g.kind));
        if !any_removed && !options.verse_per_line && transforms.is_identity() && !markers_shown {
            let mut result = self.full.clone();
            if !options.red_letter {
                result.spans.retain(|s| s.attribute != Attribute::RedLetter);
            }
            return result;
        }

        let mut after_verse_number = vec![false; if any_removed { count + 1 } else { 0 }];
        if any_removed {
            for span in &self.full.spans {
                if let Attribute::VerseNumber(_) = span.attribute {
                    if span.start + span.length <= count {
                        after_verse_number[span.start + span.length] = true;
                    }
                }
            }
        }
        let mut cut_from: Option<usize> = None;
        let mut out: Vec<u16> = Vec::with_capacity(count);
        let mut map = vec![0usize; count + 1];
        let mut cut = false;
        let mut after_greek = false;
        let mut k = 0;
        while k < count {
            map[k] = out.len();
            if removed[k] {
                if !cut {
                    cut_from = Some(k);
                }
                cut = true;
                k += 1;
                continue;
            }
            let mut unit = units[k];
            if options.verse_per_line && line_break_at[k] {
                unit = LF;
            }
            if cut {
                cut = false;
                if unit == LF && out.is_empty() {
                    cut = true;
                    k += 1;
                    continue;
                }
                if unit == LF && out[out.len() - 1] == LF {
                    let mut before = 0;
                    while before < out.len() && out[out.len() - 1 - before] == LF {
                        before += 1;
                    }
                    let mut after = 0;
                    while k + after < count && !removed[k + after] && units[k + after] == LF {
                        after += 1;
                    }
                    let mut add = after as isize - before as isize;
                    for step in 0..after {
                        map[k + step] = out.len();
                        if add > 0 {
                            out.push(LF);
                            add -= 1;
                        }
                    }
                    k += after;
                    continue;
                }
                let last = out.last().copied().unwrap_or(LF);
                if unit == 0x2060 && (last == SPACE || last == LF) {
                    cut = true;
                    k += 1;
                    continue;
                }
                if unit == SPACE
                    && (last == LF || cut_from.is_some_and(|f| f < after_verse_number.len() && after_verse_number[f]))
                {
                    cut = true;
                    k += 1;
                    continue;
                }
                if (unit == SPACE || unit == LF) && last == SPACE {
                    out.pop();
                    let mut back = k;
                    while back > 0 && map[back - 1] > out.len() {
                        map[back - 1] = out.len();
                        back -= 1;
                    }
                    map[k] = out.len();
                }
            }
            if !transforms.is_identity() {
                // accents and points are in the Basic Multilingual Plane; a surrogate is never one
                if (0xD800..=0xDFFF).contains(&unit) {
                    after_greek = false;
                } else {
                    let changed = transforms.transformed(unit as u32, after_greek);
                    after_greek = transforms.greek_state(unit as u32, after_greek);
                    match changed {
                        // taken out as if never written: spaces either side of a word that was only marks meet as at a cut
                        None => {
                            if !cut {
                                cut_from = Some(k);
                            }
                            cut = true;
                            k += 1;
                            continue;
                        }
                        Some(v) => unit = v as u16,
                    }
                }
            }
            out.push(unit);
            k += 1;
        }
        if cut && out.last() == Some(&SPACE) {
            out.pop();
        }
        map[count] = out.len();
        let mut fix = count;
        while fix > 0 && map[fix - 1] > out.len() {
            map[fix - 1] = out.len();
            fix -= 1;
        }
        self.mapped(out, &map, &removed, &units, options)
    }

    /// Where ranges of the whole text (`full`, start and length) are in the text `present` gives for `options`; one
    /// the options hide is left out, and ranges that meet or overlap are one. In order.
    pub fn ranges_in_presented(
        &self,
        options: &Presentation,
        ranges: impl IntoIterator<Item = (usize, usize)>,
    ) -> Vec<(usize, usize)> {
        // each carried through as a span, so it is moved exactly as the text's own are
        let carrier = Attribute::Link("\u{0}range".into());
        let mut carried = self.clone();
        carried.full.spans.extend(ranges.into_iter().map(|(start, length)| Span {
            start,
            length,
            attribute: carrier.clone(),
        }));
        let mut out: Vec<(usize, usize)> = Vec::new();
        for span in carried.present(options).spans.iter().filter(|s| s.attribute == carrier) {
            match out.last_mut() {
                Some(last) if span.start <= last.0 + last.1 => {
                    last.1 = last.1.max(span.start + span.length - last.0);
                }
                _ => out.push((span.start, span.length)),
            }
        }
        out
    }

    fn mapped(
        &self,
        presented: Vec<u16>,
        map: &[usize],
        removed: &[bool],
        units: &[u16],
        options: &Presentation,
    ) -> ScriptureText {
        let count = removed.len();
        let at = |offset: usize| map[offset.min(count)];
        let wholly_cut = |start: usize, length: usize| {
            if length == 0 {
                return false;
            }
            let end = count.min(start + length);
            (start..end).all(|k| removed[k]) && end > start
        };
        // a span or verse whose start was cut starts at its first content after the cut
        let first_content = |start: usize, length: usize| {
            let mut from = start;
            if from < count && removed[from] {
                while from < count
                    && from < start + length
                    && (removed[from] || units[from] == LF || units[from] == SPACE)
                {
                    from += 1;
                }
            }
            from
        };

        let mut spans = Vec::new();
        let mut dropped_notes = HashSet::new();
        for span in &self.full.spans {
            if !options.red_letter && span.attribute == Attribute::RedLetter {
                continue;
            }
            if wholly_cut(span.start, span.length) {
                if let Attribute::Footnote(id) = &span.attribute {
                    dropped_notes.insert(id.clone());
                }
                continue;
            }
            let start = at(first_content(span.start, span.length));
            let end = at(span.start + span.length);
            if end > start {
                spans.push(Span { start, length: end - start, attribute: span.attribute.clone() });
            }
        }
        let mut verses = Vec::new();
        for verse in &self.full.verses {
            let mut range: VerseRange = verse.clone();
            let mut start = at(verse.start);
            if wholly_cut(verse.start, verse.length) {
                while start > 0 && (presented[start - 1] == LF || presented[start - 1] == SPACE) {
                    start -= 1;
                }
                range.start = start;
                range.length = 0;
            } else {
                if verse.start < count && removed[verse.start] {
                    start = at(first_content(verse.start, verse.length));
                }
                range.start = start;
                range.length = at(verse.start + verse.length).saturating_sub(start);
            }
            verses.push(range);
        }
        let marker_starts: Vec<usize> =
            self.gates.iter().filter(|g| options.shows(g.kind) && is_marker(g.kind)).map(|g: &Gate| g.start).collect();
        let mut words = Vec::new();
        for word in &self.full.words {
            if wholly_cut(word.start, word.length) {
                continue;
            }
            let mut finish = word.start + word.length;
            let low = marker_starts.partition_point(|&m| m <= word.start);
            if low < marker_starts.len() && marker_starts[low] < finish {
                finish = marker_starts[low];
            }
            let start = at(word.start);
            let end = at(finish);
            if end > start {
                words.push(WordAnchor { verse: word.verse, index: word.index, start, length: end - start });
            }
        }
        let notes = self
            .full
            .notes
            .iter()
            .filter(|n| !dropped_notes.contains(&n.id))
            .map(|n| {
                let mut kept = n.clone();
                if !options.transforms.is_identity() {
                    kept.text = options.transforms.apply(&n.text);
                }
                kept
            })
            .collect();
        let mut result = ScriptureText::new(String::from_utf16_lossy(&presented), spans, verses, notes, words);
        result.identity = self.full.identity.clone();
        result
    }
}
