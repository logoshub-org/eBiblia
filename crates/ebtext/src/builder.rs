// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The format-neutral half of building a text (ScriptureViewer's `ScriptureTextBuilder`), which the OSIS builder (and
//! through it GBF) calls to write what its markup means:
//!
//!  - whitespace collapses over the four markup whitespace characters only; every other character is content;
//!  - breaks are settled lazily, at the next content: a block break is a new line, and two counted line breaks in a row
//!    make a blank line, except straight after a heading;
//!  - a verse's number is written at its first content, after any headings and breaks;
//!  - spans start lazily, at their first content: block spans before the verse number, inline spans after it;
//!  - every canonical word gets a (verse, index) anchor whose index does not depend on the reader's options;
//!  - a note's marker is joined to its word, and to punctuation glued after it, with U+2060 WORD JOINER;
//!  - what each of the reader's options shows is marked with gates, for `ParsedText::present`.

use crate::model::{
    Attribute, Gate, GateKind, LexicalData, MorphologyCode, Note, NoteKind, ParsedText, ScriptureText, Span,
    StrongsNumber, VerseRange, WordAnchor,
};
use crate::unicode;
use std::collections::HashMap;

/// A span opened with `open_span`, which starts at the next content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SpanHandle(usize);

struct ActiveNote {
    text: String,
    references: Vec<String>,
    spaced: bool,
}

#[derive(Clone, Copy)]
struct OpenGate {
    kind: GateKind,
    start: Option<usize>,
}

pub struct Builder {
    /// Show the verse number at the start of each verse (the module's setting).
    verse_numbers: bool,

    text: Vec<u16>,
    /// Where the last text outside a heading ended.
    content_end: usize,
    spans: Vec<Span>,
    verses: Vec<VerseRange>,
    notes: Vec<Note>,
    words: Vec<WordAnchor>,
    gates: Vec<Gate>,
    verse_breaks: Vec<usize>,
    open_gates: Vec<OpenGate>,
    verse_space_pending: bool,
    last_marker_gate: GateKind,
    verse_number_only_for: Option<Gate>,

    ends_with_newline: bool,
    last_scalar: Option<char>,
    needs_break: bool,
    break_count: usize,
    break_count_without_headings: usize,
    last_heading_end: Option<usize>,
    last_ungated_heading_end: Option<usize>,
    break_count_headings_off: usize,
    heading_off_end_pending: bool,
    break_count_notes_hidden: usize,
    flushing_for_note: bool,
    note_spent_breaks: Option<GateKind>,
    pending_space: bool,
    last_append_was_footnote_marker: bool,
    space_after_note: bool,

    pending_verse: Option<u32>,
    /// The verse being written; None before the first and after `end_verse`. Verse 0 is an introduction.
    pub current_verse: Option<u32>,
    current_last_verse: Option<u32>,
    current_label: Option<String>,
    verse_start: Option<usize>,
    next_word_index: HashMap<u32, usize>,

    next_span: usize,
    waiting_block: Vec<usize>,
    waiting_inline: Vec<usize>,
    span_starts: HashMap<usize, usize>,

    /// Inside a heading: a verse's number waits until after it.
    pub heading_depth: usize,
    /// Inside editorial content: no word anchors.
    pub editorial_depth: usize,
    /// Inside a tagged word: an ideograph there is not a word of its own.
    pub word_depth: usize,

    active_note: Option<ActiveNote>,

    word_index: usize,
    extendable: Option<usize>,
    glue: bool,
}

/// Whitespace that markup ignores: space, tab, CR, LF.
pub fn is_markup_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

/// Whether `raw` has anything but markup whitespace.
pub fn has_content(raw: &str) -> bool {
    raw.chars().any(|c| !is_markup_space(c))
}

fn is_word_separator(c: u32) -> bool {
    matches!(c, 0x2012..=0x2015 | 0x2E3A | 0x2E3B | 0x05BE) || unicode::is_space_separator(c)
}

fn is_edge_trimmed(c: u32) -> bool {
    unicode::is_punctuation(c) || unicode::is_symbol(c) || unicode::is_format(c)
}

/// A token SWORD's OSISLemma filter keeps with the Lemmas option off: one with a scheme not starting "lemma.".
fn is_strongs_lemma(token: &str) -> bool {
    token.contains(':') && !token.starts_with("lemma.")
}

/// The part of `scheme:value` after the first colon, or the whole token.
fn value_after_scheme(token: &str) -> &str {
    match token.find(':') {
        Some(colon) => &token[colon + 1..],
        None => token,
    }
}

impl Builder {
    pub fn new(verse_numbers: bool) -> Builder {
        Builder {
            verse_numbers,
            text: Vec::new(),
            content_end: 0,
            spans: Vec::new(),
            verses: Vec::new(),
            notes: Vec::new(),
            words: Vec::new(),
            gates: Vec::new(),
            verse_breaks: Vec::new(),
            open_gates: Vec::new(),
            verse_space_pending: false,
            last_marker_gate: GateKind::FootnoteMarker,
            verse_number_only_for: None,
            ends_with_newline: true,
            last_scalar: None,
            needs_break: false,
            break_count: 0,
            break_count_without_headings: 0,
            last_heading_end: None,
            last_ungated_heading_end: None,
            break_count_headings_off: 0,
            heading_off_end_pending: false,
            break_count_notes_hidden: 0,
            flushing_for_note: false,
            note_spent_breaks: None,
            pending_space: false,
            last_append_was_footnote_marker: false,
            space_after_note: false,
            pending_verse: None,
            current_verse: None,
            current_last_verse: None,
            current_label: None,
            verse_start: None,
            next_word_index: HashMap::new(),
            next_span: 0,
            waiting_block: Vec::new(),
            waiting_inline: Vec::new(),
            span_starts: HashMap::new(),
            heading_depth: 0,
            editorial_depth: 0,
            word_depth: 0,
            active_note: None,
            word_index: 0,
            extendable: None,
            glue: false,
        }
    }

    /// The text written so far, in UTF-16 code units.
    pub fn length(&self) -> usize {
        self.text.len()
    }

    /// Where the last text outside a heading ended.
    pub fn content_end(&self) -> usize {
        self.content_end
    }

    // Verses

    /// Starts a verse: `number` to `last_verse` for a bridge, printed as `label` when given. Verse 0 (an introduction)
    /// gets no number and no range; a later part of a verse already begun goes on counting its words.
    pub fn begin_verse(&mut self, number: u32, last_verse: Option<u32>, label: Option<String>) {
        self.end_verse(None);
        self.current_verse = Some(number);
        self.current_last_verse = last_verse;
        self.current_label = label;
        self.verse_start = None;
        self.pending_verse = (number > 0).then_some(number);
        if self.length() > 0 {
            self.pending_space = true;
            self.verse_space_pending = true;
        }
        self.word_index = if number > 0 { self.next_word_index.get(&number).copied().unwrap_or(0) } else { 0 };
        self.extendable = None;
        self.glue = false;
    }

    /// Ends the current verse's range at the text written so far, or at `end`.
    pub fn end_verse(&mut self, end: Option<usize>) {
        if let Some(gate) = self.verse_number_only_for.take() {
            self.gates.push(gate);
        }
        let Some(verse) = self.current_verse.filter(|&v| v > 0) else {
            self.current_verse = None;
            return;
        };
        let length = self.length();
        let start = self.verse_start.unwrap_or(length);
        let finish = end.unwrap_or(length).min(length).max(start);
        self.verses.push(VerseRange::new(
            verse,
            start,
            finish - start,
            self.current_last_verse,
            self.current_label.take(),
        ));
        self.next_word_index.insert(verse, self.word_index);
        self.current_verse = None;
        self.current_last_verse = None;
        self.current_label = None;
        self.pending_verse = None;
        self.verse_start = None;
    }

    // Spans

    /// Opens a span that starts at the next content: a block span before the verse number, an inline one after it.
    pub fn open_span(&mut self, block: bool) -> SpanHandle {
        self.next_span += 1;
        if block {
            self.waiting_block.push(self.next_span);
        } else {
            self.waiting_inline.push(self.next_span);
        }
        SpanHandle(self.next_span)
    }

    /// Closes a span and records it with `attribute`, unless it is empty or `attribute` is None. Returns where it
    /// started, or None if nothing was written inside it.
    pub fn close_span(&mut self, handle: SpanHandle, attribute: Option<Attribute>) -> Option<usize> {
        let Some(start) = self.span_starts.remove(&handle.0) else {
            if let Some(i) = self.waiting_inline.iter().rposition(|&id| id == handle.0) {
                self.waiting_inline.remove(i);
            } else if let Some(i) = self.waiting_block.iter().rposition(|&id| id == handle.0) {
                self.waiting_block.remove(i);
            }
            return None;
        };
        if let Some(attribute) = attribute {
            if self.length() > start {
                self.spans.push(Span { start, length: self.length() - start, attribute });
            }
        }
        Some(start)
    }

    // Gates

    /// Text from here to `end_gate` is shown by one of the reader's options; the gate starts at its first content.
    pub fn begin_gate(&mut self, kind: GateKind) {
        self.open_gates.push(OpenGate { kind, start: None });
    }

    /// Ends the gate begun last; an empty one is not kept.
    pub fn end_gate(&mut self) {
        let Some(gate) = self.open_gates.pop() else { return };
        if let Some(start) = gate.start {
            if self.length() > start {
                self.gates.push(Gate { start, length: self.length() - start, kind: gate.kind });
            }
        }
    }

    // Breaks

    /// The next content starts on a new line.
    pub fn block_break(&mut self) {
        self.needs_break = true;
        self.glue = false;
    }

    /// A line break that counts towards a blank line when `counted` (SWORD's `<br />`); `headings_only`: it counts
    /// only because headings are shown.
    pub fn line_break(&mut self, counted: bool, headings_only: bool) {
        self.block_break();
        if counted {
            self.break_count += 1;
            self.break_count_notes_hidden += 1;
            if !headings_only {
                self.break_count_without_headings += 1;
                self.break_count_headings_off += 1;
            }
        }
    }

    /// A shown heading carries its own space: the breaks counted before it make no blank line. `gated`: with headings
    /// hidden it clears nothing.
    pub fn clear_break_count(&mut self, gated: bool) {
        self.break_count = 0;
        self.break_count_without_headings = 0;
        if !gated {
            self.break_count_headings_off = 0;
        }
        self.break_count_notes_hidden = 0;
    }

    /// A heading ended here.
    pub fn mark_heading_end(&mut self, gated: bool, ends_when_hidden: bool) {
        self.last_heading_end = Some(self.length());
        if !gated {
            self.last_ungated_heading_end = Some(self.length());
        } else if ends_when_hidden {
            self.heading_off_end_pending = true;
        }
    }

    // Text

    /// The next text starts a new word.
    pub fn word_boundary(&mut self) {
        self.glue = false;
    }

    /// Appends text, collapsing runs of markup whitespace and nothing else.
    pub fn emit(&mut self, raw: &str) {
        let mut run: Vec<char> = Vec::new();
        for c in raw.chars() {
            if is_markup_space(c) {
                if !run.is_empty() {
                    self.append_run(&run);
                    run.clear();
                }
                self.pending_space = true;
                self.glue = false;
            } else {
                run.push(c);
            }
        }
        if !run.is_empty() {
            self.append_run(&run);
        }
    }

    /// Words in a hidden reading still take their indexes; they get no range.
    pub fn count_hidden_words(&mut self, raw: &str) {
        let mut run: Vec<char> = Vec::new();
        for c in raw.chars() {
            if is_markup_space(c) {
                if !run.is_empty() {
                    self.consume_words(&run, None);
                    run.clear();
                }
                self.glue = false;
            } else {
                run.push(c);
            }
        }
        if !run.is_empty() {
            self.consume_words(&run, None);
        }
    }

    /// The markers after a word as SWORD's OSIS filters print them: `<n>` per Strong's lemma token (a leading G or H
    /// dropped before a digit), `(code)` per morphology token (a leading TG or TH dropped before a digit).
    pub fn emit_word_markers(&mut self, lemma: Option<&str>, morph: Option<&str>) {
        if let Some(lemma) = lemma {
            for token in crate::model::split_spaces(lemma).filter(|t| is_strongs_lemma(t)) {
                let mut value = value_after_scheme(token);
                let chars: Vec<char> = value.chars().take(2).collect();
                if chars.len() > 1 && (chars[0] == 'G' || chars[0] == 'H') && chars[1].is_ascii_digit() {
                    value = &value[1..];
                }
                let attribute = StrongsNumber::parse(token).map(Attribute::Strongs);
                self.emit_marker(&format!("<{value}>"), attribute, GateKind::StrongsMarker);
            }
        }
        if let Some(morph) = morph {
            for token in crate::model::split_spaces(morph) {
                let mut value = value_after_scheme(token);
                let chars: Vec<char> = value.chars().take(3).collect();
                if chars.len() >= 3
                    && chars[0] == 'T'
                    && (chars[1] == 'G' || chars[1] == 'H')
                    && chars[2].is_ascii_digit()
                {
                    value = &value[2..];
                }
                let attribute = MorphologyCode::parse(token).map(Attribute::Morph);
                self.emit_marker(&format!("({value})"), attribute, GateKind::MorphMarker);
            }
        }
    }

    /// A word's span attribute: its lexical data parsed from OSIS's `lemma` and `morph`.
    pub fn word_attribute(lemma: Option<&str>, morph: Option<&str>) -> Attribute {
        Attribute::Word(LexicalData::parse(lemma, morph))
    }

    // Notes

    pub fn in_note(&self) -> bool {
        self.active_note.is_some()
    }

    /// Starts capturing a note; a note is a word boundary.
    pub fn begin_note(&mut self) {
        self.glue = false;
        self.active_note = Some(ActiveNote { text: String::new(), references: Vec::new(), spaced: false });
    }

    /// Note text, whitespace-collapsed.
    pub fn append_to_note(&mut self, raw: &str) {
        let Some(note) = self.active_note.as_mut() else { return };
        for c in raw.chars() {
            if is_markup_space(c) {
                note.spaced = true;
            } else {
                if note.spaced && !note.text.is_empty() {
                    note.text.push(' ');
                }
                note.spaced = false;
                note.text.push(c);
            }
        }
    }

    /// A reference the note cites.
    pub fn add_note_reference(&mut self, reference: String) {
        if let Some(note) = self.active_note.as_mut() {
            note.references.push(reference);
        }
    }

    /// Ends the note: when `show` and it has text or references, it is kept and its marker ("n", or "x" for a
    /// cross-reference) written, joined to the word before it.
    pub fn finish_note(&mut self, id: String, kind: NoteKind, show: bool) {
        let gate_kind =
            if kind == NoteKind::CrossReference { GateKind::CrossReferenceMarker } else { GateKind::FootnoteMarker };
        let Some(note) = self.active_note.take() else { return };
        self.glue = false;
        if show && (!note.text.is_empty() || !note.references.is_empty()) {
            self.write_note(id, kind, gate_kind, note.text, note.references);
        }
        // set last: writing the marker clears it
        self.space_after_note = note.spaced;
    }

    fn write_note(&mut self, id: String, kind: NoteKind, gate_kind: GateKind, text: String, references: Vec<String>) {
        self.notes.push(Note { id: id.clone(), text, references, kind });
        let number_waiting = self.pending_verse.is_some() && self.verse_numbers && self.heading_depth == 0;
        self.flushing_for_note = true;
        if self.needs_break {
            self.note_spent_breaks = Some(gate_kind);
        }
        self.begin_content(true);
        self.flushing_for_note = false;
        let gate_start = self.length();
        if number_waiting && self.pending_verse.is_none() {
            if let Some(number) = self.verse_start.filter(|&n| gate_start > n) {
                self.verse_number_only_for = Some(Gate { start: number, length: gate_start - number, kind: gate_kind });
            }
        }
        let last_is_space = self.last_scalar.map(is_markup_space);
        if self.length() > 0 && last_is_space == Some(false) {
            self.append("\u{2060}");
        } else if self.length() > 0 && self.verse_number_only_for.is_some() && last_is_space == Some(true) {
            let earlier = self.verse_number_only_for.unwrap();
            self.append("\u{2060}");
            let without = if earlier.kind == GateKind::CrossReferenceMarker {
                GateKind::WithoutCrossReferences
            } else {
                GateKind::WithoutFootnotes
            };
            self.gates.push(Gate { start: self.length() - 1, length: 1, kind: without });
        }
        let start = self.length();
        self.append(if kind == NoteKind::CrossReference { "x" } else { "n" });
        self.spans.push(Span { start, length: self.length() - start, attribute: Attribute::Footnote(id) });
        self.gates.push(Gate { start: gate_start, length: self.length() - gate_start, kind: gate_kind });
        self.last_marker_gate = gate_kind;
        self.last_append_was_footnote_marker = true;
        self.extendable = None;
    }

    /// Drops the note being captured (it was inside a hidden reading).
    pub fn discard_note(&mut self) {
        self.active_note = None;
        self.glue = false;
    }

    // Finish

    /// The text parsed once, with its gates and verse breaks.
    pub fn finish_parsed(mut self) -> ParsedText {
        while !self.open_gates.is_empty() {
            self.end_gate();
        }
        self.end_verse(None);
        // Spans are written as they close, the inner first: of two over the same text the one written later goes first.
        let mut spans: Vec<(usize, Span)> = self.spans.into_iter().enumerate().collect();
        spans.sort_by(|(ai, a), (bi, b)| a.start.cmp(&b.start).then(b.length.cmp(&a.length)).then(bi.cmp(ai)));
        let spans = spans.into_iter().map(|(_, s)| s).collect();
        let full = ScriptureText::new(String::from_utf16_lossy(&self.text), spans, self.verses, self.notes, self.words);
        let mut gates = self.gates;
        gates.sort_by(|a, b| a.start.cmp(&b.start).then(b.length.cmp(&a.length)));
        ParsedText { full, gates, verse_breaks: self.verse_breaks }
    }

    // Writing

    fn append(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        self.text.extend(s.encode_utf16());
        self.last_scalar = s.chars().next_back();
        self.ends_with_newline = self.last_scalar == Some('\n');
        if self.heading_depth == 0 {
            self.content_end = self.length();
        }
        if self.open_gates.is_empty() {
            self.heading_off_end_pending = false;
        }
        self.last_append_was_footnote_marker = false;
        self.space_after_note = false;
    }

    fn flush_pending(&mut self) {
        if self.needs_break {
            let length = self.length();
            let after_heading = Some(length) == self.last_heading_end;
            let after_heading_off = Some(length) == self.last_ungated_heading_end || self.heading_off_end_pending;
            if length > 0 && !self.ends_with_newline {
                self.append("\n");
            }
            let length = self.length();
            let in_heading_gate = !self.open_gates.is_empty();
            let blank = self.break_count >= 2 && length > 0 && !after_heading;
            let blank_headings_off =
                !in_heading_gate && self.break_count_headings_off >= 2 && length > 0 && !after_heading_off;
            if blank {
                self.append("\n");
                if in_heading_gate || self.break_count_without_headings < 2 || !blank_headings_off {
                    self.gates.push(Gate { start: self.length() - 1, length: 1, kind: GateKind::Heading });
                }
            } else if blank_headings_off {
                self.append("\n");
                self.gates.push(Gate { start: self.length() - 1, length: 1, kind: GateKind::WithoutHeadings });
            } else if !self.flushing_for_note && !in_heading_gate {
                if let Some(kind) = self.note_spent_breaks {
                    if self.break_count_notes_hidden >= 2 && length > 0 && !after_heading {
                        self.append("\n");
                        let without = if kind == GateKind::CrossReferenceMarker {
                            GateKind::WithoutCrossReferences
                        } else {
                            GateKind::WithoutFootnotes
                        };
                        self.gates.push(Gate { start: self.length() - 1, length: 1, kind: without });
                    }
                }
            }
            self.needs_break = false;
            self.break_count = 0;
            self.break_count_without_headings = 0;
            if !in_heading_gate {
                self.break_count_headings_off = 0;
            }
            self.pending_space = false;
        } else if self.pending_space {
            if self.length() > 0 && !self.ends_with_newline {
                self.append(" ");
                if self.verse_space_pending {
                    self.verse_breaks.push(self.length() - 1);
                }
            }
            self.pending_space = false;
        }
        self.verse_space_pending = false;
        if !self.flushing_for_note {
            self.break_count_notes_hidden = 0;
            self.note_spent_breaks = None;
        }
    }

    /// Before any content: breaks settled, block spans started, the pending verse number written, inline spans started.
    fn begin_content(&mut self, allow_verse_marker: bool) {
        let length = self.length();
        for gate in self.open_gates.iter_mut().filter(|g| g.start.is_none()) {
            gate.start = Some(length);
        }
        self.flush_pending();
        let length = self.length();
        for id in self.waiting_block.drain(..) {
            self.span_starts.insert(id, length);
        }
        if allow_verse_marker && self.heading_depth == 0 {
            self.emit_verse_marker_if_pending();
        }
        let length = self.length();
        for id in self.waiting_inline.drain(..) {
            self.span_starts.insert(id, length);
        }
    }

    fn emit_verse_marker_if_pending(&mut self) {
        let Some(verse) = self.pending_verse.take() else { return };
        self.verse_start = Some(self.length());
        if !self.verse_numbers {
            return;
        }
        let marker = match (&self.current_label, self.current_last_verse) {
            (Some(label), _) => label.clone(),
            (None, Some(last)) => format!("{verse}-{last}"),
            (None, None) => verse.to_string(),
        };
        let start = self.length();
        self.append(&marker);
        self.spans.push(Span { start, length: self.length() - start, attribute: Attribute::VerseNumber(verse) });
    }

    fn append_run(&mut self, run: &[char]) {
        let first = run[0] as u32;
        if self.space_after_note && !unicode::is_punctuation(first) {
            self.pending_space = true;
        }
        self.space_after_note = false;
        self.begin_content(true);
        self.verse_number_only_for = None;
        if self.last_append_was_footnote_marker && unicode::is_punctuation(first) {
            self.append("\u{2060}");
            self.gates.push(Gate { start: self.length() - 1, length: 1, kind: self.last_marker_gate });
        }
        let start = self.length();
        let s: String = run.iter().collect();
        self.append(&s);
        self.consume_words(run, Some(start));
    }

    /// A marker run with its own span (and gate). A word's anchor runs on over a marker inside it; `present` ends it
    /// at the marker when the marker is shown.
    fn emit_marker(&mut self, marker: &str, attribute: Option<Attribute>, gate: GateKind) {
        let number_waiting = self.pending_verse.is_some() && self.verse_numbers && self.heading_depth == 0;
        self.begin_content(true);
        let start = self.length();
        if number_waiting && self.pending_verse.is_none() {
            if let Some(number) = self.verse_start.filter(|&n| start > n) {
                self.verse_number_only_for = Some(Gate { start: number, length: start - number, kind: gate });
            }
        }
        self.append(marker);
        if let Some(attribute) = attribute {
            self.spans.push(Span { start, length: self.length() - start, attribute });
        }
        self.gates.push(Gate { start, length: self.length() - start, kind: gate });
    }

    // Word anchors

    fn anchors_words(&self) -> bool {
        self.current_verse.unwrap_or(0) > 0 && self.editorial_depth == 0 && self.active_note.is_none()
    }

    /// Splits one run of non-whitespace into words and anchors each (or only counts them, when `start` is None). A run
    /// glued to the previous word extends it; space separators and dashes split words; an ideograph outside a tagged
    /// word is a word of its own; punctuation, symbols and format characters at a word's edges are not part of it.
    fn consume_words(&mut self, run: &[char], start: Option<usize>) {
        if !self.anchors_words() {
            self.glue = false;
            return;
        }
        let mut position = start.unwrap_or(0);
        let mut core_start: Option<usize> = None;
        let mut core_end = 0;
        let mut continuing = self.glue;
        let mut ended_on_boundary = false;

        for &ch in run {
            let c = ch as u32;
            let width = if c > 0xFFFF { 2 } else { 1 };
            if is_word_separator(c) {
                self.close_segment(&mut core_start, core_end, &mut continuing, start.is_some());
                ended_on_boundary = true;
            } else if self.word_depth == 0 && unicode::is_ideographic(c) {
                self.close_segment(&mut core_start, core_end, &mut continuing, start.is_some());
                core_start = Some(position);
                core_end = position + width;
                self.close_segment(&mut core_start, core_end, &mut continuing, start.is_some());
                ended_on_boundary = true;
            } else {
                ended_on_boundary = false;
                if !is_edge_trimmed(c) {
                    if core_start.is_none() {
                        core_start = Some(position);
                    }
                    core_end = position + width;
                }
            }
            position += width;
        }
        let last_was_word = core_start.is_some() || (continuing && !ended_on_boundary);
        self.close_segment(&mut core_start, core_end, &mut continuing, start.is_some());
        self.glue = last_was_word && !ended_on_boundary;
    }

    fn close_segment(&mut self, core_start: &mut Option<usize>, core_end: usize, continuing: &mut bool, placed: bool) {
        let from = core_start.take();
        let was_continuing = std::mem::replace(continuing, false);
        let Some(from) = from else { return };
        if was_continuing {
            if placed {
                if let Some(e) = self.extendable {
                    let word = &mut self.words[e];
                    word.length = core_end - word.start;
                }
            }
            return;
        }
        match (placed, self.current_verse) {
            (true, Some(verse)) => {
                self.words.push(WordAnchor { verse, index: self.word_index, start: from, length: core_end - from });
                self.extendable = Some(self.words.len() - 1);
            }
            _ => self.extendable = None,
        }
        self.word_index += 1;
    }
}
