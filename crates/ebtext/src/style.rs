// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! How each paragraph role and each raised run looks, in neutral units (em, multiples, roles), and the resolution of a
//! chapter's paragraphs against those rules. What changes characters or offsets is the parsers' and the presentation's;
//! what changes only appearance is here. The rules are plain values with no fonts, colours or platform types, so iOS and
//! Android read the same sheet, a host overrides single roles, and resolving a chapter is done and tested once, here; each
//! platform turns the result into its paragraph styles. Ported from ScriptureViewer 0.6.0's `ScriptureStyleSheet`.

use crate::json::{JsonError, Object};
use crate::model::{Attribute, ParagraphRole, ScriptureText, Span};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Alignment {
    #[default]
    Leading,
    Center,
    Trailing,
}

impl Alignment {
    pub fn name(self) -> &'static str {
        match self {
            Alignment::Leading => "leading",
            Alignment::Center => "center",
            Alignment::Trailing => "trailing",
        }
    }

    pub fn from_name(name: &str) -> Option<Alignment> {
        [Alignment::Leading, Alignment::Center, Alignment::Trailing].into_iter().find(|a| a.name() == name)
    }
}

/// A colour by purpose; the platform's theme decides the colour itself (and its night-time one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorRole {
    Text,
    Marker,
    RedLetter,
    Link,
}

impl ColorRole {
    pub fn name(self) -> &'static str {
        match self {
            ColorRole::Text => "text",
            ColorRole::Marker => "marker",
            ColorRole::RedLetter => "redLetter",
            ColorRole::Link => "link",
        }
    }

    pub fn from_name(name: &str) -> Option<ColorRole> {
        [ColorRole::Text, ColorRole::Marker, ColorRole::RedLetter, ColorRole::Link]
            .into_iter()
            .find(|c| c.name() == name)
    }
}

/// How one paragraph role looks. Lengths are in em (multiples of the body's size), so one sheet serves every size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub size_scale: f64,
    pub bold: bool,
    pub italic: bool,
    pub alignment: Alignment,
    /// The first line's indent from the leading edge.
    pub first_line_indent: f64,
    /// Wrapped lines' indent from the leading edge.
    pub wrap_indent: f64,
    /// Space above the paragraph, dropped when it directly follows a paragraph of the same role (headings one after
    /// another).
    pub space_before: f64,
    /// Space below the paragraph. Between two blocks the gap is the larger of the first's space below and the second's
    /// space above, not their sum.
    pub space_after: f64,
}

impl Default for Block {
    /// An ordinary paragraph's: the body's size, no indent, no space.
    fn default() -> Block {
        Block {
            size_scale: 1.0,
            bold: false,
            italic: false,
            alignment: Alignment::Leading,
            first_line_indent: 0.0,
            wrap_indent: 0.0,
            space_before: 0.0,
            space_after: 0.0,
        }
    }
}

/// A raised, smaller run: verse numbers, Strong's and morphology markers, footnote markers, raised text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Superscript {
    pub size_scale: f64,
    /// The baseline's raise, in em.
    pub raise: f64,
    pub italic: bool,
    pub color: ColorRole,
}

/// A sheet's rules.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleSheet {
    /// Each role's rules; a role missing here is an ordinary paragraph (`Block::default`).
    pub blocks: HashMap<ParagraphRole, Block>,
    /// Line height, as a multiple of the font's size.
    pub line_height: f64,
    pub verse_number: Superscript,
    /// Strong's and morphology markers.
    pub lexical_marker: Superscript,
    pub footnote_marker: Superscript,
    /// The size of `small` text, as a multiple of the body's.
    pub small_scale: f64,
    /// The divine name is set as a full-size first letter and smaller capitals (LORD): the smaller letters' size, as a
    /// multiple of the body's.
    pub divine_name_scale: f64,
    /// Raised text in the text itself (`superscript`): its colour is the text's own.
    pub superscript: Superscript,
    /// A ruby gloss's size, set over its base text, as a multiple of the base's.
    pub ruby_scale: f64,
}

/// Raised text's look when a sheet gives none: a verse number's size and raise.
pub const DEFAULT_SUPERSCRIPT: Superscript =
    Superscript { size_scale: 0.7, raise: 0.33, italic: false, color: ColorRole::Text };

/// One paragraph of a chapter with its rules applied: what a platform needs to make a paragraph's style, with nothing
/// left to decide.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedBlock {
    pub start: usize,
    pub length: usize,
    pub role: ParagraphRole,
    pub style: Block,
    /// The space above, after the rules: none when the block directly follows another (the gap is carried below that).
    pub space_before: f64,
    /// The space below, after the rules: none when a block of the same role follows directly, and the larger of this and
    /// the next block's space above when another follows directly.
    pub space_after: f64,
}

impl StyleSheet {
    /// A role's rules (an ordinary paragraph's when the sheet has none for it).
    pub fn block(&self, role: ParagraphRole) -> Block {
        self.blocks.get(&role).copied().unwrap_or_default()
    }

    /// Every role's paragraph of `text`, in order, with this sheet's rules: two paragraphs directly one after the other
    /// (only the line end between them) have one gap, the larger of the first's space below and the second's above,
    /// carried below the first; none when they have the same role.
    pub fn resolve_blocks(&self, text: &ScriptureText) -> Vec<ResolvedBlock> {
        self.resolve_block_spans(&text.spans)
    }

    /// `resolve_blocks` over a text's spans, or its paragraph spans alone (`encoded::block_spans`, which reads no more of
    /// the bytes than these): the other spans are passed over.
    pub fn resolve_block_spans(&self, spans: &[Span]) -> Vec<ResolvedBlock> {
        let mut out: Vec<ResolvedBlock> = Vec::new();
        let mut previous_end: Option<usize> = None;
        for span in spans {
            let Attribute::Block(role) = span.attribute else { continue };
            let style = self.block(role);
            let mut block = ResolvedBlock {
                start: span.start,
                length: span.length,
                role,
                style,
                space_before: style.space_before,
                space_after: style.space_after,
            };
            if let Some(last) = out.last_mut().filter(|_| previous_end.map(|e| e + 1) == Some(span.start)) {
                if last.role == role {
                    last.space_after = 0.0;
                } else {
                    last.space_after = last.space_after.max(block.space_before);
                }
                block.space_before = 0.0;
            }
            previous_end = Some(span.start + span.length);
            out.push(block);
        }
        out
    }

    /// PocketSword's look: its earlier web view's rules (verse numbers raised at 70%, Strong's grey and italic, bold
    /// headings), with the heading levels set apart as USFM 3 sets them (the book's title 1.3 em, a major section 1.15,
    /// a section 1.0; a second-level section bold italic, a psalm's title italic), and USFM 3's other roles in this
    /// sheet's terms (USFM 3.0.11, `usfm_sb.sty`: centred, right-aligned, indented, hanging, italic): an indent level is
    /// 1 em, headings are left-aligned with a margin above and below, and only the book's titles are centred. Poetry is
    /// indented by its level and wraps flush with its first line.
    pub fn classic() -> StyleSheet {
        use Alignment::{Center, Trailing};
        use ParagraphRole::*;
        let heading = 0.6;
        let b = Block::default();
        // a heading's paragraph, with a margin above and below
        let titled = |block: Block| Block { space_before: heading, space_after: heading, ..block };
        let indent = |first: f64, wrap: f64| Block { first_line_indent: first, wrap_indent: wrap, ..b };
        let italic_indent = |n: f64| Block { italic: true, first_line_indent: n, wrap_indent: n, ..b };
        let half = Block { space_before: heading / 2.0, space_after: heading / 2.0, ..b };
        let blocks: Vec<(ParagraphRole, Block)> = vec![
            // titles and headings
            (Mt1, titled(Block { size_scale: 1.3, bold: true, alignment: Center, ..b })),
            (Mt2, titled(Block { size_scale: 1.05, italic: true, alignment: Center, ..b })),
            (Mt3, titled(Block { size_scale: 1.05, bold: true, alignment: Center, ..b })),
            (Mt4, titled(Block { alignment: Center, ..b })),
            (Mte1, titled(Block { size_scale: 1.3, bold: true, alignment: Center, ..b })),
            (Mte2, titled(Block { size_scale: 1.05, italic: true, alignment: Center, ..b })),
            (Cl, titled(Block { size_scale: 1.05, bold: true, ..b })),
            (Cd, titled(Block { italic: true, ..b })),
            (Ms1, titled(Block { size_scale: 1.15, bold: true, ..b })),
            (Ms2, titled(Block { bold: true, ..b })),
            (Ms3, titled(Block { italic: true, ..b })),
            // the earlier web view set every heading bold and left-aligned, scope and parallel lines included
            (Mr, Block { bold: true, ..b }),
            (S1, titled(Block { bold: true, ..b })),
            (S2, titled(Block { bold: true, italic: true, ..b })),
            (S3, Block { italic: true, ..half }),
            (S4, Block { italic: true, ..b }),
            (Sr, Block { bold: true, ..b }),
            (R, Block { bold: true, ..b }),
            // a psalm's superscription is the psalm's own text, not a heading: italic, as USFM 3 and most printed Bibles
            (D, titled(Block { italic: true, ..b })),
            (Sp, titled(Block { italic: true, ..b })),
            (Qa, titled(Block { bold: true, ..b })),
            // paragraphs; an ordinary one has no role
            (M, b),
            (Pi1, indent(1.0, 1.0)),
            (Pi2, indent(2.0, 2.0)),
            (Pi3, indent(3.0, 3.0)),
            (Mi, indent(1.0, 1.0)),
            (Pc, Block { alignment: Center, ..b }),
            (Pr, Block { alignment: Trailing, ..b }),
            (Po, half),
            (Cls, Block { alignment: Trailing, ..b }),
            (Pmo, indent(1.0, 1.0)),
            (Pm, indent(1.0, 1.0)),
            (Pmc, indent(1.0, 1.0)),
            (Pmr, Block { alignment: Trailing, ..b }),
            (Ph1, indent(0.0, 1.0)),
            (Ph2, indent(1.0, 2.0)),
            (Ph3, indent(2.0, 3.0)),
            (Lit, Block { bold: true, alignment: Trailing, ..b }),
            // poetry: indented by its level, wrapping flush with its first line
            (Q1, indent(1.0, 1.0)),
            (Q2, indent(2.0, 2.0)),
            (Q3, indent(3.0, 3.0)),
            (Q4, indent(4.0, 4.0)),
            (Qc, Block { alignment: Center, ..b }),
            (Qr, Block { italic: true, alignment: Trailing, ..b }),
            (Qm1, indent(2.0, 2.0)),
            (Qm2, indent(3.0, 3.0)),
            (Qm3, indent(4.0, 4.0)),
            (Qd, italic_indent(1.0)),
            // lists
            (Li1, indent(1.0, 1.0)),
            (Li2, indent(2.0, 2.0)),
            (Li3, indent(3.0, 3.0)),
            (Li4, indent(4.0, 4.0)),
            (Lim1, indent(2.0, 2.0)),
            (Lim2, indent(3.0, 3.0)),
            (Lim3, indent(4.0, 4.0)),
            (Lim4, indent(5.0, 5.0)),
            (Lh, b),
            (Lf, b),
            // introductions
            (Imt1, titled(Block { size_scale: 1.05, bold: true, alignment: Center, ..b })),
            (Imt2, titled(Block { italic: true, alignment: Center, ..b })),
            (Imt3, titled(Block { bold: true, alignment: Center, ..b })),
            (Imt4, titled(Block { italic: true, alignment: Center, ..b })),
            (Imte1, titled(Block { size_scale: 1.05, bold: true, alignment: Center, ..b })),
            (Imte2, titled(Block { italic: true, alignment: Center, ..b })),
            (Is1, titled(Block { bold: true, ..b })),
            (Is2, titled(Block { italic: true, ..b })),
            (Iot, titled(Block { bold: true, ..b })),
            (Io1, indent(1.0, 1.0)),
            (Io2, indent(2.0, 2.0)),
            (Io3, indent(3.0, 3.0)),
            (Io4, indent(4.0, 4.0)),
            (Ip, b),
            (Ipi, indent(1.0, 1.0)),
            (Im, b),
            (Imi, indent(1.0, 1.0)),
            (Ipq, italic_indent(1.0)),
            (Imq, italic_indent(1.0)),
            (Ipr, Block { italic: true, alignment: Trailing, ..b }),
            (Iq1, italic_indent(1.0)),
            (Iq2, italic_indent(2.0)),
            (Iq3, italic_indent(3.0)),
            (Ili1, indent(1.0, 1.0)),
            (Ili2, indent(2.0, 2.0)),
            (Iex, half),
        ];
        StyleSheet {
            blocks: blocks.into_iter().collect(),
            line_height: 1.4,
            verse_number: Superscript { size_scale: 0.7, raise: 0.33, italic: false, color: ColorRole::Text },
            // the earlier web view set Strong's numbers at 70% inside small text (about 83%): about 58% of the body
            lexical_marker: Superscript { size_scale: 0.58, raise: 0.33, italic: true, color: ColorRole::Marker },
            footnote_marker: Superscript { size_scale: 0.7, raise: 0.33, italic: false, color: ColorRole::Marker },
            small_scale: 0.9,
            divine_name_scale: 0.85,
            superscript: DEFAULT_SUPERSCRIPT,
            ruby_scale: 0.5,
        }
    }

    /// The sheet as JSON, roles keyed by their names:
    /// `{"blocks": {"q1": {"sizeScale": 1, "bold": false, "italic": false, "alignment": "leading", "firstLineIndent": 1,
    /// "wrapIndent": 1, "spaceBefore": 0, "spaceAfter": 0}, …}, "lineHeight": 1.4, "verseNumber": {"sizeScale": 0.7,
    /// "raise": 0.33, "italic": false, "color": "text"}, "lexicalMarker": …, "footnoteMarker": …, "smallScale": 0.9,
    /// "divineNameScale": 0.85, "superscript": …, "rubyScale": 0.5}`.
    pub fn to_json(&self) -> String {
        let mut roles: Vec<_> = self.blocks.iter().collect();
        roles.sort_by_key(|(role, _)| role.name());
        let blocks: Map<String, Value> =
            roles.into_iter().map(|(role, b)| (role.name().to_string(), block_json(b))).collect();
        json!({
            "blocks": blocks,
            "lineHeight": self.line_height,
            "verseNumber": superscript_json(&self.verse_number),
            "lexicalMarker": superscript_json(&self.lexical_marker),
            "footnoteMarker": superscript_json(&self.footnote_marker),
            "smallScale": self.small_scale,
            "divineNameScale": self.divine_name_scale,
            "superscript": superscript_json(&self.superscript),
            "rubyScale": self.ruby_scale,
        })
        .to_string()
    }

    /// A sheet from JSON (`to_json`'s form). A role's name no reader knows is ignored, so a newer sheet still loads; a
    /// sheet saved before ScriptureViewer 0.5.0 names `mt`, `ms` and `io`, which are `mt1`, `ms1` and `io1` (a numbered
    /// name, where both are there, wins). Left out, a block's `spaceAfter` is 0, `divineNameScale` 0.85, `superscript`
    /// `DEFAULT_SUPERSCRIPT` and `rubyScale` 0.5.
    pub fn from_json(json: &str) -> Result<StyleSheet, JsonError> {
        let value: Value = serde_json::from_str(json).map_err(|e| JsonError(e.to_string()))?;
        let o = Object::of(&value, "the style sheet")?;
        let raw = o.object("blocks").ok_or_else(|| JsonError("the style sheet: no blocks".into()))?;
        let mut blocks = HashMap::new();
        for (name, value) in raw {
            let Some(role) = ParagraphRole::named(name) else { continue };
            let block = read_block(value)?;
            if role.name() == name || !blocks.contains_key(&role) {
                blocks.insert(role, block);
            }
        }
        Ok(StyleSheet {
            blocks,
            line_height: o.float("lineHeight")?,
            verse_number: read_superscript(o.required("verseNumber")?)?,
            lexical_marker: read_superscript(o.required("lexicalMarker")?)?,
            footnote_marker: read_superscript(o.required("footnoteMarker")?)?,
            small_scale: o.float("smallScale")?,
            divine_name_scale: o.optional_float("divineNameScale")?.unwrap_or(0.85),
            superscript: match o.optional("superscript") {
                Some(s) => read_superscript(s)?,
                None => DEFAULT_SUPERSCRIPT,
            },
            ruby_scale: o.optional_float("rubyScale")?.unwrap_or(0.5),
        })
    }
}

/// A role's rules as the sheet's JSON gives them: `{"sizeScale", "bold", "italic", "alignment", "firstLineIndent",
/// "wrapIndent", "spaceBefore", "spaceAfter"}`.
pub fn block_json(b: &Block) -> Value {
    json!({
        "sizeScale": b.size_scale,
        "bold": b.bold,
        "italic": b.italic,
        "alignment": b.alignment.name(),
        "firstLineIndent": b.first_line_indent,
        "wrapIndent": b.wrap_indent,
        "spaceBefore": b.space_before,
        "spaceAfter": b.space_after,
    })
}

fn superscript_json(s: &Superscript) -> Value {
    json!({"sizeScale": s.size_scale, "raise": s.raise, "italic": s.italic, "color": s.color.name()})
}

fn read_block(value: &Value) -> Result<Block, JsonError> {
    let o = Object::of(value, "a block")?;
    let alignment = o.string("alignment")?;
    Ok(Block {
        size_scale: o.float("sizeScale")?,
        bold: o.boolean("bold")?,
        italic: o.boolean("italic")?,
        alignment: Alignment::from_name(&alignment)
            .ok_or_else(|| JsonError(format!("a block: the alignment {alignment} is not known")))?,
        first_line_indent: o.float("firstLineIndent")?,
        wrap_indent: o.float("wrapIndent")?,
        space_before: o.float("spaceBefore")?,
        space_after: o.optional_float("spaceAfter")?.unwrap_or(0.0),
    })
}

fn read_superscript(value: &Value) -> Result<Superscript, JsonError> {
    let o = Object::of(value, "a raised run's rules")?;
    let color = o.string("color")?;
    Ok(Superscript {
        size_scale: o.float("sizeScale")?,
        raise: o.float("raise")?,
        italic: o.boolean("italic")?,
        color: ColorRole::from_name(&color)
            .ok_or_else(|| JsonError(format!("a raised run's rules: the colour {color} is not known")))?,
    })
}
