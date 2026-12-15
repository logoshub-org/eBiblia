// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ThML entries (dictionaries, devotionals, commentaries, books), made into text as ScriptureViewer's `ThMLParser`
//! makes them, after SWORD's ThML filter:
//!
//!   b, strong bold; i, em, added italic; small small text; br, hr a line break; p a paragraph
//!   div…, blockquote, center, ul, ol, pre, address, table, tr: a break before and after
//!   h1 major heading, h2 section heading, h3–h6 subsection heading; li a list item
//!   a href= a link (sword:// and web links); scripRef a scripture link; note a footnote marker, its body apart
//!   sync a Strong's or morphology marker; head, script, style, ThML.head, insertIndex not shown; anything else its text
//!
//! Text is whitespace-collapsed as a browser would.

use crate::markup::{tokenize, Attributes, MarkupSink};
use crate::model::{
    Attribute, Gate, GateKind, MorphologyCode, Note, NoteKind, ParagraphRole, ParsedText, Scheme, ScriptureText, Span,
    StrongsNumber, VerseRange,
};
use crate::text_buffer::{trimmed_horizontal, TextBuffer};
use crate::Profile;

/// One entry with no verse around it.
pub fn parse(entry: &str) -> ParsedText {
    let mut builder = ThmlBuilder::default();
    tokenize(&clean(entry), &mut builder);
    builder.finish()
}

/// A chapter's entries, `(verse, text)` in order (a ThML commentary or Bible): with the commentary profile each verse's
/// number is on a line of its own, with the chapter profile it runs into the text.
pub fn parse_chapter(entries: &[(u32, &str)], profile: Profile) -> ParsedText {
    let mut builder = ThmlBuilder::default();
    for &(verse, text) in entries {
        if verse > 0 && profile.builds_verse_ranges() {
            builder.begin_verse(verse, profile == Profile::Commentary);
        }
        tokenize(&clean(text), &mut builder);
    }
    builder.finish()
}

fn clean(s: &str) -> String {
    s.replace('\0', "")
}

#[derive(Clone)]
enum Kind {
    Plain,
    Span(Attribute),
    Block(ParagraphRole),
    Note(String, NoteKind),
    Skipped,
}

struct Frame {
    name: String,
    kind: Kind,
    start: Option<usize>,
    breaks_after: bool,
    paragraph_after: bool,
    passage_from_text: bool,
    note_offset: Option<usize>,
}

struct NoteDraft {
    text: TextBuffer,
    references: Vec<String>,
}

impl NoteDraft {
    fn append(&mut self, raw: &str) {
        let mut run = String::new();
        for c in raw.chars() {
            if matches!(c, ' ' | '\t' | '\n' | '\r') {
                if !run.is_empty() {
                    self.text.append(&run);
                    run.clear();
                }
                if !(self.text.is_empty() || self.text.last_unit() == Some(0x20)) {
                    self.text.append(" ");
                }
            } else {
                run.push(c);
            }
        }
        if !run.is_empty() {
            self.text.append(&run);
        }
    }
}

#[derive(Default)]
struct ThmlBuilder {
    gates: Vec<Gate>,
    text: TextBuffer,
    spans: Vec<Span>,
    verses: Vec<VerseRange>,
    open_verse: Option<(u32, usize)>,
    notes: Vec<Note>,
    stack: Vec<Frame>,
    unstarted: usize,
    skip_depth: usize,
    ends_with_newline_not: bool,
    needs_break: bool,
    br_count: usize,
    pending_space: bool,
    hold_breaks: Option<bool>,
    active_note: Option<NoteDraft>,
    note_count: usize,
}

const ENTITY_NAMES: [&str; 17] = [
    "&nbsp;", "&mdash;", "&ndash;", "&hellip;", "&lsquo;", "&rsquo;", "&ldquo;", "&rdquo;", "&middot;", "&bull;",
    "&copy;", "&deg;", "&c;", "&laquo;", "&raquo;", "&sect;", "&para;",
];
const ENTITY_VALUES: [&str; 17] = [
    "\u{00A0}", "\u{2014}", "\u{2013}", "\u{2026}", "\u{2018}", "\u{2019}", "\u{201C}", "\u{201D}", "\u{00B7}",
    "\u{2022}", "\u{00A9}", "\u{00B0}", "&c.", "\u{00AB}", "\u{00BB}", "\u{00A7}", "\u{00B6}",
];

/// The HTML entities ThML authors use beyond XML's five, replaced in this order.
fn decode_named_entities(s: &str) -> std::borrow::Cow<'_, str> {
    if !s.contains('&') {
        return s.into();
    }
    let mut result = s.to_string();
    for (name, value) in ENTITY_NAMES.iter().zip(ENTITY_VALUES) {
        if result.contains(name) {
            result = result.replace(name, value);
        }
    }
    result.into()
}

impl ThmlBuilder {
    fn length(&self) -> usize {
        self.text.len()
    }

    fn ends_with_newline(&self) -> bool {
        // true for an empty text, as the oracle starts it
        !self.ends_with_newline_not
    }

    fn begin_verse(&mut self, verse: u32, number_on_own_line: bool) {
        self.close_verse();
        self.needs_break = true;
        self.br_count = self.br_count.min(1);
        self.hold_breaks = None;
        self.begin_content();
        let start = self.length();
        let marker = verse.to_string();
        self.append(&marker);
        self.spans.push(Span { start, length: marker.len(), attribute: Attribute::VerseNumber(verse) });
        self.open_verse = Some((verse, start));
        self.needs_break = false;
        self.br_count = 0;
        self.pending_space = false;
        self.hold_breaks = Some(number_on_own_line);
    }

    fn close_verse(&mut self) {
        let Some((verse, start)) = self.open_verse.take() else { return };
        let mut end = self.length();
        while end > start {
            let unit = self.text.unit(end - 1);
            if unit != Some(0x20) && unit != Some(0x0A) {
                break;
            }
            end -= 1;
        }
        self.verses.push(VerseRange::new(verse, start, end - start, None, None));
    }

    fn push(&mut self, name: &str, kind: Kind, self_closing: bool) {
        self.push_frame(name, kind, self_closing, false, false, false);
    }

    fn push_frame(
        &mut self,
        name: &str,
        kind: Kind,
        self_closing: bool,
        breaks_after: bool,
        paragraph_after: bool,
        passage_from_text: bool,
    ) {
        if self_closing {
            return;
        }
        match kind {
            Kind::Span(_) | Kind::Block(_) => self.unstarted += 1,
            Kind::Skipped => self.skip_depth += 1,
            _ => {}
        }
        let note_offset = if passage_from_text { self.active_note.as_ref().map(|n| n.text.len()) } else { None };
        self.stack.push(Frame {
            name: name.to_string(),
            kind,
            start: None,
            breaks_after,
            paragraph_after,
            passage_from_text,
            note_offset,
        });
    }

    fn heading(&mut self, name: &str, role: ParagraphRole, self_closing: bool) {
        self.block_edge();
        self.push_frame(name, Kind::Block(role), self_closing, true, false, false);
    }

    /// A list item inside a list item ends the outer item's paragraph.
    fn split_open_list_item(&mut self) {
        let Some(index) = self.stack.iter().rposition(|f| f.name == "li") else { return };
        if let Kind::Block(role) = self.stack[index].kind {
            match self.stack[index].start {
                Some(start) => self.add_span(Some(start), Attribute::Block(role)),
                None => self.unstarted -= 1,
            }
            self.stack[index].kind = Kind::Plain;
        }
    }

    fn close_top_frame(&mut self) {
        let Some(frame) = self.stack.pop() else { return };
        match frame.kind {
            Kind::Span(mut attribute) => {
                match frame.start {
                    None => self.unstarted -= 1,
                    Some(start) => {
                        if frame.passage_from_text && self.length() > start {
                            attribute =
                                Attribute::Link(format!("passage:{}", self.text.substring(start, self.length())));
                        }
                        self.add_span(Some(start), attribute);
                    }
                }
                if frame.passage_from_text {
                    if let (Some(offset), Some(note)) = (frame.note_offset, self.active_note.as_mut()) {
                        let reference = trimmed_horizontal(&note.text.substring(offset, note.text.len()));
                        if !reference.is_empty() {
                            note.references.push(reference);
                        }
                    }
                }
            }
            Kind::Block(role) => {
                match frame.start {
                    None => self.unstarted -= 1,
                    Some(start) => self.add_span(Some(start), Attribute::Block(role)),
                }
                self.needs_break = true;
            }
            Kind::Note(id, kind) => self.finish_note(id, kind),
            Kind::Skipped => self.skip_depth -= 1,
            Kind::Plain => {}
        }
        if frame.paragraph_after {
            self.paragraph_break();
        } else if frame.breaks_after {
            self.block_edge();
        }
    }

    fn add_span(&mut self, start: Option<usize>, attribute: Attribute) {
        if let Some(start) = start.filter(|&s| self.length() > s) {
            self.spans.push(Span { start, length: self.length() - start, attribute });
        }
    }

    fn line_break(&mut self) {
        self.needs_break = true;
        self.br_count += 1;
    }

    fn block_edge(&mut self) {
        self.needs_break = true;
    }

    fn paragraph_break(&mut self) {
        self.needs_break = true;
        self.br_count += 2;
    }

    fn append(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        self.text.append(s);
        self.ends_with_newline_not = self.text.last_unit() != Some(0x0A);
    }

    fn flush_pending(&mut self) {
        if let Some(own_line) = self.hold_breaks.take() {
            if own_line {
                self.needs_break = true;
                self.br_count = self.br_count.min(1);
            } else {
                self.needs_break = false;
                self.br_count = 0;
                self.pending_space = false;
            }
        }
        if self.needs_break {
            if self.length() > 0 && !self.ends_with_newline() {
                self.append("\n");
            }
            if self.br_count >= 2 && self.length() > 0 && !self.text.has_suffix(&[0x0A, 0x0A]) {
                self.append("\n");
            }
            self.needs_break = false;
            self.br_count = 0;
            self.pending_space = false;
        } else if self.pending_space {
            if self.length() > 0 && !self.ends_with_newline() {
                self.append(" ");
            }
            self.pending_space = false;
        }
    }

    fn begin_content(&mut self) {
        self.flush_pending();
        if self.unstarted > 0 {
            let length = self.length();
            for frame in self.stack.iter_mut().filter(|f| f.start.is_none()) {
                if matches!(frame.kind, Kind::Span(_) | Kind::Block(_)) {
                    frame.start = Some(length);
                    self.unstarted -= 1;
                }
            }
        }
    }

    fn emit(&mut self, raw: &str) {
        let mut run = String::new();
        for c in raw.chars() {
            if matches!(c, ' ' | '\t' | '\n' | '\r') {
                if !run.is_empty() {
                    self.begin_content();
                    self.append(&run);
                    run.clear();
                }
                self.pending_space = true;
            } else {
                run.push(c);
            }
        }
        if !run.is_empty() {
            self.begin_content();
            self.append(&run);
        }
    }

    fn sync(&mut self, a: &Attributes) {
        let Some(value) = a.get("value").filter(|v| !v.is_empty()) else { return };
        match a.get("type").map(str::to_lowercase).as_deref() {
            Some("strongs") | Some("lemma") => {
                let digits = value.trim_start_matches(['G', 'H']);
                self.begin_content();
                let start = self.length();
                let marker = format!("<{digits}>");
                self.append(&marker);
                let length = self.length() - start;
                if let Some(number) = StrongsNumber::parse(value) {
                    self.spans.push(Span { start, length, attribute: Attribute::Strongs(number) });
                }
                self.gates.push(Gate { start, length, kind: GateKind::StrongsMarker });
            }
            Some("morph") => {
                self.begin_content();
                let start = self.length();
                let marker = format!("({value})");
                self.append(&marker);
                let length = self.length() - start;
                let code = MorphologyCode::new(Scheme::Robinson, value.to_string(), None);
                self.spans.push(Span { start, length, attribute: Attribute::Morph(code) });
                self.gates.push(Gate { start, length, kind: GateKind::MorphMarker });
            }
            _ => {}
        }
    }

    fn finish_note(&mut self, id: String, kind: NoteKind) {
        let Some(note) = self.active_note.take() else { return };
        let body = trimmed_horizontal(&note.text.to_string());
        if body.is_empty() && note.references.is_empty() {
            return;
        }
        self.notes.push(Note { id: id.clone(), text: body, references: note.references, kind });
        self.begin_content();
        let start = self.length();
        self.append(if kind == NoteKind::CrossReference { "x" } else { "n" });
        self.spans.push(Span { start, length: 1, attribute: Attribute::Footnote(id) });
        self.gates.push(Gate { start, length: 1, kind: GateKind::FootnoteMarker });
    }

    fn anchor_target(a: &Attributes) -> Option<String> {
        let href = a.get("href").filter(|h| !h.is_empty() && !h.starts_with('#'))?;
        let lower = href.to_lowercase();
        (lower.starts_with("sword://") || lower.starts_with("http://") || lower.starts_with("https://"))
            .then(|| href.to_string())
    }

    fn scripture_target(a: &Attributes) -> Option<String> {
        if let Some(osis) = a.get("osisRef").filter(|o| !o.is_empty()) {
            return Some(format!("osis:{osis}"));
        }
        a.get("passage").filter(|p| !p.is_empty()).map(|p| format!("passage:{p}"))
    }

    fn finish(mut self) -> ParsedText {
        while !self.stack.is_empty() {
            self.close_top_frame();
        }
        self.close_verse();
        self.text.drop_trailing(|u| u == 0x20 || u == 0x0A);
        let total = self.length();
        let spans = self
            .spans
            .into_iter()
            .filter_map(|s| {
                let end = (s.start + s.length).min(total);
                (end > s.start).then(|| Span { start: s.start, length: end - s.start, attribute: s.attribute })
            })
            .collect();
        let verses = self
            .verses
            .into_iter()
            .filter_map(|v| {
                let end = (v.start + v.length).min(total);
                (end > v.start).then(|| VerseRange::new(v.verse, v.start, end - v.start, None, None))
            })
            .collect();
        let full = ScriptureText::new(self.text.to_string(), spans, verses, self.notes, Vec::new());
        let gates = self
            .gates
            .into_iter()
            .filter_map(|g| {
                let end = (g.start + g.length).min(total);
                (end > g.start).then_some(Gate { start: g.start, length: end - g.start, kind: g.kind })
            })
            .collect();
        ParsedText { full, gates, verse_breaks: Vec::new() }
    }
}

impl MarkupSink for ThmlBuilder {
    fn start_element(&mut self, name: &str, a: &Attributes, self_closing: bool) {
        if self.skip_depth > 0 {
            self.push(name, Kind::Skipped, self_closing);
            return;
        }
        match name {
            "head" | "ThML.head" | "script" | "style" | "insertIndex" => self.push(name, Kind::Skipped, self_closing),
            "b" | "strong" => self.push(name, Kind::Span(Attribute::Bold), self_closing),
            "i" | "em" | "added" => self.push(name, Kind::Span(Attribute::Italic), self_closing),
            "sup" => self.push(name, Kind::Span(Attribute::Superscript), self_closing),
            "small" => self.push(name, Kind::Span(Attribute::Small), self_closing),
            "br" | "hr" => self.line_break(),
            "p" => {
                self.paragraph_break();
                self.push_frame(name, Kind::Plain, self_closing, false, true, false);
            }
            "div" | "div1" | "div2" | "div3" | "div4" | "div5" | "div6" | "blockquote" | "center" | "ul" | "ol"
            | "pre" | "address" | "table" | "tr" => {
                self.block_edge();
                self.push_frame(name, Kind::Plain, self_closing, true, false, false);
            }
            "h1" => self.heading(name, ParagraphRole::Ms1, self_closing),
            "h2" => self.heading(name, ParagraphRole::S1, self_closing),
            "h3" => self.heading(name, ParagraphRole::S2, self_closing),
            "h4" => self.heading(name, ParagraphRole::S3, self_closing),
            "h5" | "h6" => self.heading(name, ParagraphRole::S4, self_closing),
            "li" => {
                self.block_edge();
                self.split_open_list_item();
                let depth = self.stack.iter().filter(|f| f.name == "ul" || f.name == "ol").count();
                self.push(name, Kind::Block(ParagraphRole::list_item(depth.max(1))), self_closing);
            }
            "td" | "th" => {
                self.pending_space = true;
                self.push(name, Kind::Plain, self_closing);
            }
            "a" => match Self::anchor_target(a) {
                Some(target) => self.push(name, Kind::Span(Attribute::Link(target)), self_closing),
                None => self.push(name, Kind::Plain, self_closing),
            },
            "scripRef" => {
                let target = Self::scripture_target(a);
                if let Some(note) = self.active_note.as_mut() {
                    if let Some(reference) = a.get("osisRef").or_else(|| a.get("passage")).filter(|r| !r.is_empty()) {
                        note.references.push(reference.to_string());
                    }
                }
                if let Some(target) = target {
                    self.push(name, Kind::Span(Attribute::Link(target)), self_closing);
                } else if !self_closing {
                    self.push_frame(name, Kind::Span(Attribute::Link("passage:".into())), false, false, false, true);
                } else {
                    self.push(name, Kind::Plain, self_closing);
                }
            }
            "note" => {
                if self_closing {
                    return;
                }
                self.note_count += 1;
                let id = self.note_count.to_string();
                let is_cross = matches!(a.get("type"), Some("x") | Some("crossReference"));
                let kind = if is_cross { NoteKind::CrossReference } else { NoteKind::Footnote };
                self.active_note = Some(NoteDraft { text: TextBuffer::default(), references: Vec::new() });
                self.push(name, Kind::Note(id, kind), false);
            }
            "sync" => self.sync(a),
            _ => self.push(name, Kind::Plain, self_closing),
        }
    }

    fn end_element(&mut self, name: &str) {
        if let Some(index) = self.stack.iter().rposition(|f| f.name == name) {
            while self.stack.len() > index {
                self.close_top_frame();
            }
        }
    }

    fn characters(&mut self, raw: &str) {
        if self.skip_depth != 0 {
            return;
        }
        let t = decode_named_entities(raw);
        if let Some(note) = self.active_note.as_mut() {
            note.append(&t);
            return;
        }
        self.emit(&t);
    }
}
