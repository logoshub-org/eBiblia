// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! OSIS as SWORD modules store it, made into text (ScriptureViewer's `OSISParser` and `OSISBuilder`): one element stack
//! for the whole chapter, as containers span verse entries; the verse numbers written by the builder, as raw entries
//! carry none; poetry as milestones; SWORD's rules for titles, pre-verse headings, quotations, variants and notes.

use crate::builder::{has_content, Builder, SpanHandle};
use crate::markup::{tokenize, Attributes, MarkupSink};
use crate::model::{Attribute, GateKind, NoteKind, ParagraphRole, ParsedText};
use crate::Profile;

/// Which reading to keep where a module offers variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variants {
    Primary,
    Secondary,
    All,
}

/// The module's settings (its conf and markup decide them, not the reader).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OsisOptions {
    pub variants: Variants,
    /// Show the verse number at the start of each verse.
    pub verse_numbers: bool,
    /// Supply quotation marks for `<q>` without a `marker`: the conf's `OSISqToTick`, on unless it says false.
    pub quote_marks: bool,
}

impl Default for OsisOptions {
    fn default() -> Self {
        OsisOptions { variants: Variants::Primary, verse_numbers: true, quote_marks: true }
    }
}

/// Parses a chapter's entries, `(verse, text)` in order (verse 0 the introduction), as one stream.
pub fn parse_chapter(entries: &[(u32, &str)], options: OsisOptions, profile: Profile) -> ParsedText {
    let mut builder = OsisBuilder::new(options);
    for &(verse, text) in entries {
        if profile.builds_verse_ranges() {
            builder.begin_verse(verse);
        }
        tokenize(text, &mut builder);
    }
    builder.finish()
}

/// Parses one fragment with no verse around it.
pub fn parse(osis: &str, options: OsisOptions) -> ParsedText {
    let mut builder = OsisBuilder::new(options);
    tokenize(osis, &mut builder);
    builder.finish()
}

#[derive(Clone)]
enum Kind {
    Plain,
    Span(Attribute, bool),
    Title(ParagraphRole),
    Word(Option<String>, Option<String>),
    Note(String),
    Skip,
}

#[derive(Clone)]
struct Frame {
    name: String,
    kind: Kind,
    break_after: bool,
    handle: Option<SpanHandle>,
    editorial: bool,
    word_boundary: bool,
    saved_section: Option<Option<String>>,
    closing_text: Option<String>,
    paragraph: bool,
    gated: bool,
}

impl Frame {
    fn new(name: &str, kind: Kind, break_after: bool) -> Frame {
        Frame {
            name: name.to_string(),
            kind,
            break_after,
            handle: None,
            editorial: false,
            word_boundary: false,
            saved_section: None,
            closing_text: None,
            paragraph: false,
            gated: false,
        }
    }

    fn paragraph(mut self) -> Frame {
        self.paragraph = true;
        self
    }
}

struct MilestoneBlock {
    id: Option<String>,
    role: ParagraphRole,
    handle: SpanHandle,
}

struct OsisBuilder {
    options: OsisOptions,
    out: Builder,
    preverse_open: bool,
    preverse_heading_open: bool,
    /// The element stack's depth when the pre-verse region began.
    preverse_depth: usize,
    note_ordinal: usize,
    stack: Vec<Frame>,
    skip_depth: usize,
    section_kind: Option<String>,
    line: Option<MilestoneBlock>,
    division: Option<MilestoneBlock>,
    red_quote: Option<(Option<String>, SpanHandle)>,
    note_type: String,
    divine_name_depth: usize,
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value.filter(|v| !v.is_empty()).map(str::to_string)
}

const BREAKING_DIV_TYPES: [&str; 7] =
    ["x-p", "paragraph", "section", "subSection", "majorSection", "introduction", "outline"];
const SECTION_DIV_TYPES: [&str; 3] = ["section", "subSection", "majorSection"];

/// Swift's `Int(String)`: optional sign, ASCII digits, nothing else.
pub(crate) fn swift_int(s: &str) -> Option<i64> {
    s.parse::<i64>().ok()
}

impl OsisBuilder {
    fn new(options: OsisOptions) -> OsisBuilder {
        OsisBuilder {
            options,
            out: Builder::new(options.verse_numbers),
            preverse_open: false,
            preverse_heading_open: false,
            preverse_depth: 0,
            note_ordinal: 0,
            stack: Vec::new(),
            skip_depth: 0,
            section_kind: None,
            line: None,
            division: None,
            red_quote: None,
            note_type: String::new(),
            divine_name_depth: 0,
        }
    }

    fn begin_verse(&mut self, number: u32) {
        self.close_short_lived_frames();
        self.out.begin_verse(number, None, None);
    }

    /// Notes, titles, hidden readings and words belong to one entry: one left open is closed at the verse's end.
    fn close_short_lived_frames(&mut self) {
        let first = self
            .stack
            .iter()
            .position(|f| matches!(f.kind, Kind::Note(_) | Kind::Skip | Kind::Title(_) | Kind::Word(_, _)));
        if let Some(first) = first {
            while self.stack.len() > first {
                self.close_top_frame();
            }
        }
    }

    fn finish(mut self) -> ParsedText {
        self.out.end_verse(None);
        while !self.stack.is_empty() {
            self.close_top_frame();
        }
        self.end_red_quote();
        self.end_line();
        self.end_division();
        self.out.finish_parsed()
    }

    fn open_preverse_heading_if_needed(&mut self, raw: &str) {
        if !self.preverse_open
            || self.preverse_heading_open
            || self.out.in_note()
            || self.stack.iter().any(|f| f.name == "title")
            // a list item or a tagged word begun in the region is the verse's own text (the BSB closes the region in
            // the middle of a verse in 66 places, as at Num 1:33)
            || self.stack.iter().skip(self.preverse_depth).any(|f| f.name == "item" || f.name == "w")
            || !has_content(raw)
        {
            return;
        }
        self.start_title("x-preverse", ParagraphRole::S1, false);
        self.preverse_heading_open = true;
    }

    fn close_preverse_heading(&mut self) {
        if !self.preverse_heading_open {
            return;
        }
        self.preverse_heading_open = false;
        if let Some(index) = self.stack.iter().rposition(|f| f.name == "x-preverse") {
            while self.stack.len() > index {
                self.close_top_frame();
            }
        }
    }

    fn title_role(&self, a: &Attributes) -> ParagraphRole {
        match a.get("type") {
            Some("main") => ParagraphRole::Mt1,
            Some("chapter") => ParagraphRole::Cl,
            Some("scope") => ParagraphRole::Mr,
            Some("parallel") => ParagraphRole::R,
            Some("psalm") => ParagraphRole::D,
            Some("acrostic") => ParagraphRole::Qa,
            _ => match self.section_kind.as_deref() {
                Some("majorSection") => ParagraphRole::Ms1,
                Some("subSection") => ParagraphRole::S2,
                _ => ParagraphRole::S1,
            },
        }
    }

    fn start_title(&mut self, name: &str, role: ParagraphRole, canonical: bool) {
        self.out.block_break();
        let gated = !(canonical && role != ParagraphRole::Qa);
        self.out.clear_break_count(gated);
        let mut frame = Frame::new(name, Kind::Title(role), true);
        frame.editorial = !role.is_canonical();
        frame.gated = gated;
        self.push(frame);
    }

    fn start_div(&mut self, a: &Attributes, self_closing: bool) {
        let ty = a.get("type").unwrap_or("");
        let breaks = BREAKING_DIV_TYPES.contains(&ty);
        let paragraph = ty == "x-p" || ty == "paragraph";
        let role = match ty {
            "introduction" => Some(ParagraphRole::Ip),
            "outline" => Some(ParagraphRole::Io1),
            _ => None,
        };

        if self_closing && (a.get("subType") == Some("x-preverse") || a.get("subtype") == Some("x-preverse")) {
            if a.get("sID").is_some() {
                self.preverse_open = true;
                self.preverse_depth = self.stack.len();
            } else if a.get("eID").is_some() {
                self.close_preverse_heading();
                self.preverse_open = false;
            }
            return;
        }

        if self_closing {
            if let Some(eid) = a.get("eID") {
                if self.division.as_ref().and_then(|d| d.id.as_deref()) == Some(eid) {
                    self.end_division();
                }
                if breaks {
                    self.break_for(paragraph);
                }
                return;
            }
            if breaks {
                self.break_for(paragraph);
            }
            if SECTION_DIV_TYPES.contains(&ty) {
                self.section_kind = Some(ty.to_string());
            }
            if let Some(role) = role {
                self.end_division();
                let handle = self.out.open_span(true);
                self.division = Some(MilestoneBlock { id: a.get("sID").map(str::to_string), role, handle });
            }
            return;
        }

        if breaks {
            self.break_for(paragraph);
        }
        let kind = match role {
            Some(role) => Kind::Span(Attribute::Block(role), true),
            None => Kind::Plain,
        };
        let mut frame = Frame::new("div", kind, breaks);
        frame.paragraph = paragraph;
        if SECTION_DIV_TYPES.contains(&ty) {
            frame.saved_section = Some(self.section_kind.take());
            self.section_kind = Some(ty.to_string());
        }
        self.push(frame);
    }

    fn break_for(&mut self, paragraph: bool) {
        if paragraph {
            self.paragraph_break();
        } else {
            self.out.block_break();
        }
    }

    fn push(&mut self, mut frame: Frame) {
        match frame.kind {
            Kind::Span(_, block) => frame.handle = Some(self.out.open_span(block)),
            Kind::Title(_) | Kind::Word(_, _) => frame.handle = Some(self.out.open_span(false)),
            Kind::Skip => self.skip_depth += 1,
            Kind::Plain | Kind::Note(_) => {}
        }
        if let Kind::Title(_) = frame.kind {
            self.out.heading_depth += 1;
        }
        if frame.gated {
            self.out.begin_gate(GateKind::Heading);
        }
        if frame.editorial {
            self.out.editorial_depth += 1;
        }
        if frame.word_boundary {
            self.out.word_boundary();
        }
        self.stack.push(frame);
    }

    fn close_top_frame(&mut self) {
        // The closing quotation mark belongs inside the frame, as SWORD renders it.
        if let Some(closing) = self.stack.last_mut().and_then(|f| f.closing_text.take()) {
            self.characters(&closing);
        }
        let Some(frame) = self.stack.pop() else { return };
        match &frame.kind {
            Kind::Plain => {}
            Kind::Span(attribute, _) => {
                if *attribute == Attribute::DivineName {
                    self.divine_name_depth -= 1;
                }
                if let Some(handle) = frame.handle {
                    self.out.close_span(handle, Some(attribute.clone()));
                }
            }
            Kind::Title(role) => {
                self.out.heading_depth -= 1;
                if let Some(handle) = frame.handle {
                    self.out.close_span(handle, Some(Attribute::Block(*role)));
                }
                self.out.mark_heading_end(frame.gated, false);
                if frame.gated {
                    self.out.end_gate();
                }
            }
            Kind::Word(lemma, morph) => {
                self.out.word_depth -= 1;
                let started = frame.handle.and_then(|h| {
                    self.out.close_span(h, Some(Builder::word_attribute(lemma.as_deref(), morph.as_deref())))
                });
                if started.is_some() {
                    self.out.emit_word_markers(lemma.as_deref(), morph.as_deref());
                }
            }
            Kind::Skip => self.skip_depth -= 1,
            Kind::Note(id) => self.finish_note(id.clone()),
        }
        if frame.name == "x-preverse" {
            self.preverse_heading_open = false;
        }
        if frame.editorial {
            self.out.editorial_depth -= 1;
        }
        if frame.word_boundary {
            self.out.word_boundary();
        }
        if let Some(saved) = frame.saved_section {
            self.section_kind = saved;
        }
        if frame.break_after {
            self.break_for(frame.paragraph);
        }
    }

    // Quotations

    /// SWORD's `<q>` rules: an opening `<q>` or `<q sID/>` starts the words of Christ when `who="Jesus"`, then prints
    /// its mark; a closing `</q>` or `<q eID/>` prints its mark, then ends them. A `<q/>` with neither id is ignored.
    fn start_quote(&mut self, a: &Attributes, self_closing: bool) {
        let red = a.get("who") == Some("Jesus");
        let mark = self.quote_mark(a);
        if !self_closing {
            let kind = if red { Kind::Span(Attribute::RedLetter, false) } else { Kind::Plain };
            let mut frame = Frame::new("q", kind, false);
            frame.closing_text = mark.clone();
            self.push(frame);
            if let Some(mark) = mark {
                self.characters(&mark);
            }
            return;
        }
        if a.get("sID").is_some() {
            if red {
                self.end_red_quote();
                let handle = self.out.open_span(false);
                self.red_quote = Some((a.get("sID").map(str::to_string), handle));
            }
            if let Some(mark) = mark {
                self.characters(&mark);
            }
        } else if let Some(eid) = a.get("eID") {
            if let Some(mark) = mark {
                self.characters(&mark);
            }
            let same = self.red_quote.as_ref().is_some_and(|(id, _)| id.as_deref() == Some(eid));
            if a.get("who") == Some("Jesus") || same {
                self.end_red_quote();
            }
        }
    }

    fn quote_mark(&self, a: &Attributes) -> Option<String> {
        if let Some(marker) = a.get("marker") {
            return (!marker.is_empty()).then(|| marker.to_string());
        }
        if !self.options.quote_marks {
            return None;
        }
        let level = swift_int(a.get("level").unwrap_or("")).unwrap_or(1);
        Some(if level % 2 == 1 { "\"" } else { "'" }.to_string())
    }

    fn end_red_quote(&mut self) {
        if let Some((_, handle)) = self.red_quote.take() {
            self.out.close_span(handle, Some(Attribute::RedLetter));
        }
    }

    // Milestone blocks

    fn start_line(&mut self, a: &Attributes, self_closing: bool) {
        let role = if a.get("type") == Some("selah") {
            ParagraphRole::Qr
        } else {
            ParagraphRole::poetry(swift_int(a.get("level").unwrap_or("")).unwrap_or(1))
        };
        if self_closing {
            if a.get("eID").is_some() {
                self.end_line();
            } else if a.get("sID").is_some() {
                self.end_line();
                self.out.block_break();
                let handle = self.out.open_span(true);
                self.line = Some(MilestoneBlock { id: a.get("sID").map(str::to_string), role, handle });
            }
        } else {
            self.out.block_break();
            self.push(Frame::new("l", Kind::Span(Attribute::Block(role), true), true).paragraph());
        }
    }

    fn end_line(&mut self) {
        if let Some(l) = self.line.take() {
            self.out.close_span(l.handle, Some(Attribute::Block(l.role)));
            self.line_break();
        }
    }

    fn end_division(&mut self) {
        if let Some(d) = self.division.take() {
            self.out.close_span(d.handle, Some(Attribute::Block(d.role)));
            self.out.block_break();
        }
    }

    // Breaks

    fn paragraph_break(&mut self) {
        self.out.line_break(self.br_counts(), self.br_counts_only_with_headings());
    }

    fn line_break(&mut self) {
        self.out.line_break(self.br_counts(), self.br_counts_only_with_headings());
    }

    fn br_counts_only_with_headings(&self) -> bool {
        self.skip_depth == 0 && self.preverse_open
    }

    fn br_counts(&self) -> bool {
        self.skip_depth == 0
    }

    // Notes

    fn finish_note(&mut self, id: String) {
        if !self.out.in_note() {
            return;
        }
        if self.skip_depth != 0 {
            self.out.discard_note();
            return;
        }
        let is_cross = self.note_type == "crossReference";
        let show = self.note_type != "x-strongsMarkup" && self.note_type != "strongsMarkup";
        self.out.finish_note(id, if is_cross { NoteKind::CrossReference } else { NoteKind::Footnote }, show);
    }
}

impl MarkupSink for OsisBuilder {
    fn start_element(&mut self, name: &str, a: &Attributes, self_closing: bool) {
        match name {
            "milestone" => {
                if a.get("type") == Some("x-p") {
                    self.out.block_break();
                }
            }
            "div" => self.start_div(a, self_closing),
            "p" | "lg" => {
                self.paragraph_break();
                if !self_closing {
                    self.push(Frame::new(name, Kind::Plain, true).paragraph());
                }
            }
            "l" => self.start_line(a, self_closing),
            "list" => {
                self.out.block_break();
                if !self_closing {
                    self.push(Frame::new(name, Kind::Plain, true));
                }
            }
            "item" => {
                self.out.block_break();
                if self_closing {
                    return;
                }
                let depth = self.stack.iter().filter(|f| f.name == "list").count();
                self.push(Frame::new(name, Kind::Span(Attribute::Block(ParagraphRole::list_item(depth)), true), true));
            }
            "lb" => self.line_break(),
            "title" => {
                if self_closing {
                    return;
                }
                let role = self.title_role(a);
                self.start_title(name, role, a.get("canonical") == Some("true"));
            }
            "speaker" => {
                if !self_closing {
                    self.start_title(name, ParagraphRole::Sp, true);
                }
            }
            "w" => {
                if self_closing {
                    if self.skip_depth == 0 && !self.out.in_note() {
                        let lemma = non_empty(a.get("lemma"));
                        let morph = non_empty(a.get("morph"));
                        self.out.emit_word_markers(lemma.as_deref(), morph.as_deref());
                    }
                    return;
                }
                self.out.word_boundary();
                self.out.word_depth += 1;
                self.push(Frame::new(name, Kind::Word(non_empty(a.get("lemma")), non_empty(a.get("morph"))), false));
            }
            "transChange" | "foreign" => {
                if !self_closing {
                    self.push(Frame::new(name, Kind::Span(Attribute::Italic, false), false));
                }
            }
            "hi" => {
                if self_closing {
                    return;
                }
                let kind = match a.get("type") {
                    Some("italic") | Some("emphasis") => Kind::Span(Attribute::Italic, false),
                    Some("bold") => Kind::Span(Attribute::Bold, false),
                    Some("small-caps") | Some("small") => Kind::Span(Attribute::Small, false),
                    Some("super") | Some("superscript") => Kind::Span(Attribute::Superscript, false),
                    _ => Kind::Plain,
                };
                self.push(Frame::new(name, kind, false));
            }
            "divineName" => {
                if !self_closing {
                    self.divine_name_depth += 1;
                    self.push(Frame::new(name, Kind::Span(Attribute::DivineName, false), false));
                }
            }
            "q" => self.start_quote(a, self_closing),
            "seg" => {
                if self_closing {
                    return;
                }
                if a.get("type") == Some("x-variant") {
                    let sub = a.get("subType").unwrap_or("");
                    let drop = match self.options.variants {
                        Variants::Primary => sub == "x-2",
                        Variants::Secondary => sub == "x-1",
                        Variants::All => false,
                    };
                    let mut frame = Frame::new(name, if drop { Kind::Skip } else { Kind::Plain }, false);
                    frame.word_boundary = true;
                    self.push(frame);
                } else {
                    self.push(Frame::new(name, Kind::Plain, false));
                }
            }
            "note" => {
                if self_closing {
                    return;
                }
                if !self.out.in_note() {
                    self.note_ordinal += 1;
                    let id = match a.get("osisID") {
                        Some(id) => id.to_string(),
                        None => format!("{}.{}", self.out.current_verse.unwrap_or(0), self.note_ordinal),
                    };
                    self.note_type = a.get("type").unwrap_or("").to_string();
                    self.out.begin_note();
                    self.push(Frame::new(name, Kind::Note(id), false));
                } else {
                    self.push(Frame::new(name, Kind::Plain, false));
                }
            }
            "reference" => {
                if self_closing {
                    return;
                }
                let target = a.get("osisRef").unwrap_or("");
                let printed = a.get("passage").unwrap_or("");
                if self.out.in_note() {
                    if !target.is_empty() || !printed.is_empty() {
                        self.out.add_note_reference(if target.is_empty() { printed } else { target }.to_string());
                    }
                    self.push(Frame::new(name, Kind::Plain, false));
                } else if !target.is_empty() {
                    self.push(Frame::new(name, Kind::Span(Attribute::Link(format!("osis:{target}")), false), false));
                } else if !printed.is_empty() {
                    self.push(Frame::new(
                        name,
                        Kind::Span(Attribute::Link(format!("passage:{printed}")), false),
                        false,
                    ));
                } else {
                    self.push(Frame::new(name, Kind::Plain, false));
                }
            }
            "chapter" | "verse" => {}
            _ => {
                if !self_closing {
                    self.push(Frame::new(name, Kind::Plain, false));
                }
            }
        }
    }

    fn end_element(&mut self, name: &str) {
        if let Some(index) = self.stack.iter().rposition(|f| f.name == name) {
            while self.stack.len() > index {
                self.close_top_frame();
            }
        }
    }

    fn characters(&mut self, original: &str) {
        self.open_preverse_heading_if_needed(original);
        let upper;
        let raw = if self.divine_name_depth > 0 {
            upper = original.to_uppercase();
            upper.as_str()
        } else {
            original
        };
        if self.out.in_note() {
            self.out.append_to_note(raw);
            return;
        }
        if self.skip_depth > 0 {
            self.out.count_hidden_words(raw);
            return;
        }
        self.out.emit(raw);
    }
}
