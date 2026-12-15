// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! TEI dictionary entries, made into text as ScriptureViewer's `TEIParser` makes them, after SWORD's TEI filter:
//!
//!   entryFree n=… the entry's number or name in bold first; orth, tr bold; pron, pos, gen, case, gram, number italic
//!   hi rend= italic or bold; lb a line break; p a paragraph; sense n=… a new line, the number in bold
//!   ref a link (`sword://Work/Key`); note a footnote marker, its body apart
//!   list, item one paragraph per item; table, row, cell one line per row; anything else its text
//!
//! Text is whitespace-collapsed as a browser would.

use crate::markup::{tokenize, Attributes, MarkupSink};
use crate::model::{Attribute, Gate, GateKind, Note, NoteKind, ParagraphRole, ParsedText, ScriptureText, Span};
use crate::text_buffer::{trimmed_horizontal, TextBuffer};

/// One entry; `module` names the work of a link that names none.
pub fn parse(entry: &str, module: Option<&str>) -> ParsedText {
    let mut builder = TeiBuilder { module: module.map(str::to_string), ..TeiBuilder::default() };
    tokenize(&entry.replace('\0', ""), &mut builder);
    builder.finish()
}

#[derive(Clone)]
enum Kind {
    Plain,
    Span(Attribute),
    Block(ParagraphRole),
    Note(String),
}

struct Frame {
    name: String,
    kind: Kind,
    start: Option<usize>,
    counts_as_break: bool,
}

#[derive(Default)]
struct TeiBuilder {
    module: Option<String>,
    gates: Vec<Gate>,
    text: TextBuffer,
    spans: Vec<Span>,
    notes: Vec<Note>,
    stack: Vec<Frame>,
    unstarted: usize,
    not_ends_with_newline: bool,
    needs_break: bool,
    br_count: usize,
    pending_space: bool,
    active_note: Option<TextBuffer>,
}

/// RFC 3986's unreserved characters kept, everything else percent-encoded as UTF-8 with upper-case hex.
fn percent_encoded(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out += &format!("%{b:02X}");
        }
    }
    out
}

impl TeiBuilder {
    fn length(&self) -> usize {
        self.text.len()
    }

    fn push(&mut self, name: &str, kind: Kind, self_closing: bool, counts_as_break: bool) {
        if self_closing {
            return;
        }
        if matches!(kind, Kind::Span(_) | Kind::Block(_)) {
            self.unstarted += 1;
        }
        self.stack.push(Frame { name: name.to_string(), kind, start: None, counts_as_break });
    }

    fn close_top_frame(&mut self) {
        let Some(frame) = self.stack.pop() else { return };
        match frame.kind {
            Kind::Span(attribute) => match frame.start {
                None => self.unstarted -= 1,
                Some(start) => self.add_span(start, attribute),
            },
            Kind::Block(role) => {
                match frame.start {
                    None => self.unstarted -= 1,
                    Some(start) => self.add_span(start, Attribute::Block(role)),
                }
                self.needs_break = true;
            }
            Kind::Note(id) => self.finish_note(id),
            Kind::Plain => {}
        }
        if frame.counts_as_break {
            self.line_break();
        }
        if matches!(frame.name.as_str(), "row" | "list" | "table") {
            self.needs_break = true;
        }
    }

    fn add_span(&mut self, start: usize, attribute: Attribute) {
        if self.length() > start {
            self.spans.push(Span { start, length: self.length() - start, attribute });
        }
    }

    /// `lb` and `p` alike: a break that counts towards a blank line.
    fn line_break(&mut self) {
        self.needs_break = true;
        self.br_count += 1;
    }

    fn append(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        self.text.append(s);
        self.not_ends_with_newline = self.text.last_unit() != Some(0x0A);
    }

    fn flush_pending(&mut self) {
        if self.needs_break {
            if self.length() > 0 && self.not_ends_with_newline {
                self.append("\n");
            }
            if self.br_count >= 2 && self.length() > 0 {
                self.append("\n");
            }
            self.needs_break = false;
            self.br_count = 0;
            self.pending_space = false;
        } else if self.pending_space {
            if self.length() > 0 && self.not_ends_with_newline {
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

    fn emit_inline(&mut self, s: &str, attribute: Attribute) {
        self.begin_content();
        let start = self.length();
        self.append(s);
        self.spans.push(Span { start, length: self.length() - start, attribute });
    }

    fn finish_note(&mut self, id: String) {
        let Some(note) = self.active_note.take() else { return };
        let body = trimmed_horizontal(&note.to_string());
        if body.is_empty() {
            return;
        }
        self.notes.push(Note { id: id.clone(), text: body, references: Vec::new(), kind: NoteKind::Footnote });
        self.begin_content();
        let start = self.length();
        self.append("n");
        self.spans.push(Span { start, length: 1, attribute: Attribute::Footnote(id) });
        self.gates.push(Gate { start, length: 1, kind: GateKind::FootnoteMarker });
    }

    /// `Work:Key` and `osisRef` as `sword://Work/Key`; a target with no work belongs to the entry's module.
    fn link_target(&self, a: &Attributes) -> Option<String> {
        let target = a.get("osisRef").or_else(|| a.get("target")).filter(|t| !t.is_empty())?;
        let (work, key) = match target.split_once(':') {
            Some((work, key)) => (work, key),
            None => ("", target),
        };
        let module = if work.is_empty() { self.module.as_deref().unwrap_or("") } else { work };
        Some(format!("sword://{}/{}", percent_encoded(module), percent_encoded(key)))
    }

    fn finish(mut self) -> ParsedText {
        while !self.stack.is_empty() {
            self.close_top_frame();
        }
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
        let full = ScriptureText::new(self.text.to_string(), spans, Vec::new(), self.notes, Vec::new());
        let gates = self
            .gates
            .into_iter()
            .filter(|g| g.start < total)
            .map(|g| Gate { start: g.start, length: g.length.min(total - g.start), kind: g.kind })
            .collect();
        ParsedText { full, gates, verse_breaks: Vec::new() }
    }
}

impl MarkupSink for TeiBuilder {
    fn start_element(&mut self, name: &str, a: &Attributes, self_closing: bool) {
        match name {
            "entryFree" => {
                if self_closing {
                    return;
                }
                self.push(name, Kind::Plain, false, false);
                if let Some(n) = a.get("n").filter(|n| !n.is_empty()) {
                    self.emit_inline(n, Attribute::Bold);
                }
            }
            "orth" | "tr" => {
                let kind = if self_closing { Kind::Plain } else { Kind::Span(Attribute::Bold) };
                self.push(name, kind, self_closing, false);
            }
            "pron" | "pos" | "gen" | "case" | "gram" | "number" => {
                self.push(name, Kind::Span(Attribute::Italic), self_closing, false)
            }
            "hi" => {
                let kind = match a.get("rend") {
                    Some("italic") | Some("ital") => Kind::Span(Attribute::Italic),
                    Some("bold") => Kind::Span(Attribute::Bold),
                    _ => Kind::Plain,
                };
                self.push(name, kind, self_closing, false);
            }
            "lb" => self.line_break(),
            "p" => {
                self.line_break();
                self.push(name, Kind::Plain, self_closing, true);
            }
            "sense" => {
                self.line_break();
                if !self_closing {
                    self.push(name, Kind::Plain, false, false);
                }
                if let Some(n) = a.get("n").filter(|n| !n.is_empty()) {
                    self.emit_inline(n, Attribute::Bold);
                    self.pending_space = true;
                }
            }
            "ref" => match self.link_target(a) {
                Some(target) => self.push(name, Kind::Span(Attribute::Link(target)), self_closing, false),
                None => self.push(name, Kind::Plain, self_closing, false),
            },
            "note" => {
                if self_closing {
                    return;
                }
                let id = (self.notes.len() + 1).to_string();
                self.active_note = Some(TextBuffer::default());
                self.push(name, Kind::Note(id), false, false);
            }
            "list" | "table" | "row" => {
                self.line_break();
                self.push(name, Kind::Plain, self_closing, false);
            }
            "item" => {
                self.line_break();
                let depth = self.stack.iter().filter(|f| f.name == "list").count();
                self.push(name, Kind::Block(ParagraphRole::list_item(depth.max(1))), self_closing, false);
            }
            "cell" => {
                self.pending_space = true;
                self.push(name, Kind::Plain, self_closing, false);
            }
            _ => self.push(name, Kind::Plain, self_closing, false),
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
        if let Some(note) = self.active_note.as_mut() {
            let mut run = String::new();
            for c in raw.chars() {
                if matches!(c, ' ' | '\t' | '\n' | '\r') {
                    if !run.is_empty() {
                        note.append(&run);
                        run.clear();
                    }
                    if !(note.is_empty() || note.last_unit() == Some(0x20)) {
                        note.append(" ");
                    }
                } else {
                    run.push(c);
                }
            }
            if !run.is_empty() {
                note.append(&run);
            }
            return;
        }
        self.emit(raw);
    }
}
