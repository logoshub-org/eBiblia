// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! The text's rules (`ebtext`'s `tap`, `copying`, `highlight`, `validation`, `json`, `style`, `detail` and the model's
//! own), each a call over a text's encoded bytes, as the texts for the reader give them: where a tap lands, what a copy
//! gives, where highlights paint, what is wrong with a text, the text as JSON and back, a heading put above it, the
//! sections of a detail pane made one text, and a chapter's paragraphs with a style sheet's rules. A call reads the
//! bytes and keeps nothing: no handle, any thread.

use ebtext::encoded;
use ebtext::{
    DetailContent, DetailSection, Highlight, HighlightStyle, HighlightTarget, ParagraphRole, ScriptureText, StyleSheet,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::ffi::c_char;

use crate::text::Encoded;
use crate::{answer, json_arg, optional_text, text, EbBuffer, Failure, Payload, Table};

/// A JSON result that is a string of JSON already (the text's, the sheet's).
struct RawJson(String);

impl Payload for RawJson {
    fn into_bytes(self) -> Vec<u8> {
        self.0.into_bytes()
    }
}

/// The encoded text at `bytes`, read.
unsafe fn read(bytes: *const u8, len: usize) -> Result<ScriptureText, Failure> {
    if bytes.is_null() {
        return Err(Failure::argument("no text"));
    }
    let bytes = std::slice::from_raw_parts(bytes, len);
    encoded::decode(bytes).map_err(|e| Failure::argument(format!("the text does not read: {e:?}")))
}

fn copied_json(copied: &ebtext::CopiedText) -> Value {
    let verses = copied.verses.as_ref().map(|v| json!({"first": v.start(), "last": v.end()}));
    json!({"text": copied.text, "verses": verses, "takesInVerseNumber": copied.takes_in_verse_number})
}

fn tap_json(target: &ebtext::TapTarget) -> Value {
    let c = &target.context;
    let context = json!({
        "offset": c.offset,
        "verse": c.verse,
        "wordIndex": c.word_index,
        "passage": c.passage.as_ref().map(ebtext::json::identity),
    });
    json!({
        "kind": target.kind,
        "key": target.key,
        "attributes": target.attributes,
        "context": context,
        "strongs": target.strongs.as_ref().map(ebtext::json::strongs),
        "morphology": target.morphology.as_ref().map(ebtext::json::morph),
        "lexicalData": target.lexical_data.as_ref().map(ebtext::json::lexical),
    })
}

/// A highlight as the caller gives it: a verse, or a range, and its style.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HighlightArg {
    verse: Option<u32>,
    start: Option<i64>,
    length: Option<i64>,
    style: StyleArg,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StyleArg {
    name: String,
    colour: Option<String>,
}

impl HighlightArg {
    fn highlight(self) -> Result<Highlight, Failure> {
        let target = match (self.verse, self.start, self.length) {
            (Some(verse), None, None) => HighlightTarget::Verse(verse),
            (None, Some(start), Some(length)) => HighlightTarget::Range { start, length },
            _ => return Err(Failure::argument("a highlight is a verse, or a start and a length")),
        };
        Ok(Highlight { target, style: HighlightStyle { name: self.style.name, colour: self.style.colour } })
    }
}

/// Where a tap at a UTF-16 `offset` of the text lands: the target (below), or null when it lands on nothing to tap.
///
/// # Safety
/// `bytes` points to `len` bytes; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_text_tap(bytes: *const u8, len: usize, offset: u32, out: *mut EbBuffer) -> i32 {
    answer(out, || Ok(read(bytes, len)?.tap_target(offset as usize).as_ref().map_or(Value::Null, tap_json)))
}

/// A UTF-16 range of the text as copied: `{"text", "verses": {"first", "last"} or null, "takesInVerseNumber"}`.
///
/// # Safety
/// `bytes` points to `len` bytes; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_text_copied(
    bytes: *const u8,
    len: usize,
    start: i64,
    length: i64,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || Ok(copied_json(&read(bytes, len)?.copied_range(start, length))))
}

/// One verse of the text as copied, as `eb_text_copied` gives it; null when the text has no such verse.
///
/// # Safety
/// `bytes` points to `len` bytes; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_text_copied_verse(bytes: *const u8, len: usize, verse: u32, out: *mut EbBuffer) -> i32 {
    answer(out, || Ok(read(bytes, len)?.copied_verse(verse).as_ref().map_or(Value::Null, copied_json)))
}

/// Where highlights paint in the text.
///
/// # Safety
/// `bytes` points to `len` bytes; `highlights` is a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_text_highlights(
    bytes: *const u8,
    len: usize,
    highlights: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let given: Vec<HighlightArg> = json_arg(highlights, "highlights")?;
        let given = given.into_iter().map(HighlightArg::highlight).collect::<Result<Vec<_>, _>>()?;
        let resolved = read(bytes, len)?.resolve(&given);
        Ok(Value::Array(
            resolved
                .iter()
                .map(|r| {
                    json!({"start": r.start, "length": r.length,
                           "style": {"name": r.style.name, "colour": r.style.colour}})
                })
                .collect(),
        ))
    })
}

/// `eb_text_blocks`' columns: a paragraph's start and length (UTF-16), its role's name (a string: start and length), and
/// the space above and below it in em, each a double as two cells (its IEEE 754 bits, the low 32 first).
pub const EB_BLOCK_START: u32 = 0;
pub const EB_BLOCK_LENGTH: u32 = 1;
pub const EB_BLOCK_ROLE: u32 = 2;
pub const EB_BLOCK_SPACE_BEFORE: u32 = 4;
pub const EB_BLOCK_SPACE_AFTER: u32 = 6;
pub const EB_BLOCK_COLUMNS: u32 = 8;

/// A double as two cells: its bits, the low 32 first.
fn double_cells(value: f64) -> [u32; 2] {
    let bits = value.to_bits();
    [bits as u32, (bits >> 32) as u32]
}

/// The text's paragraphs with a style sheet's rules: a table (`EB_BLOCK_*`). Only the paragraph spans are read
/// (`encoded::block_spans`), not the whole text, since this is asked each time a text is shown.
///
/// # Safety
/// `bytes` points to `len` bytes; `sheet` is a C string or null; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_text_blocks(bytes: *const u8, len: usize, sheet: *const c_char, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let sheet = match optional_text(sheet, "style sheet")? {
            Some(json) => StyleSheet::from_json(json).map_err(|e| Failure::argument(e.to_string()))?,
            None => StyleSheet::classic(),
        };
        if bytes.is_null() {
            return Err(Failure::argument("no text"));
        }
        let spans = encoded::block_spans(std::slice::from_raw_parts(bytes, len))
            .map_err(|e| Failure::argument(format!("the text does not read: {e:?}")))?;
        let mut table = Table::new(EB_BLOCK_COLUMNS as usize);
        for b in sheet.resolve_block_spans(&spans) {
            let role = table.text(b.role.name());
            let (before, after) = (double_cells(b.space_before), double_cells(b.space_after));
            table.row(&[b.start as u32, b.length as u32, role[0], role[1], before[0], before[1], after[0], after[1]]);
        }
        Ok(table)
    })
}

/// What is wrong with the text, by the model's rules: [string], empty when nothing is.
///
/// # Safety
/// `bytes` points to `len` bytes; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_text_problems(bytes: *const u8, len: usize, out: *mut EbBuffer) -> i32 {
    answer(out, || Ok(json!(read(bytes, len)?.validation_problems())))
}

/// The text as JSON (the form `eb_text_from_json` reads).
///
/// # Safety
/// `bytes` points to `len` bytes; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_text_json(bytes: *const u8, len: usize, out: *mut EbBuffer) -> i32 {
    answer(out, || Ok(RawJson(read(bytes, len)?.to_json())))
}

/// A text from JSON (another provider's): encoded text.
///
/// # Safety
/// `json` is a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_text_from_json(json: *const c_char, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let read =
            ScriptureText::from_json(text(json, "text's JSON")?).map_err(|e| Failure::argument(e.to_string()))?;
        Ok(Encoded(encoded::encode(&read)))
    })
}

/// The text with a heading on a line of its own above it, in a paragraph role (by its name, "s1"): encoded text.
///
/// # Safety
/// `bytes` points to `len` bytes; `heading` and `role` are C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_text_prepending_heading(
    bytes: *const u8,
    len: usize,
    heading: *const c_char,
    role: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let (heading, name) = (text(heading, "heading")?, text(role, "role")?);
        let role = ParagraphRole::named(name).ok_or_else(|| Failure::argument(format!("no role {name}")))?;
        Ok(Encoded(encoded::encode(&read(bytes, len)?.prepending_heading(heading, role))))
    })
}

/// A detail pane's sections made one text: `count` sections, each a title (or null) and a text's encoded bytes.
///
/// # Safety
/// `titles`, `texts` and `lengths` each point to `count` items (or are null when `count` is 0); each title is a C string or
/// null; each text points to its length's bytes; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_text_combined(
    titles: *const *const c_char,
    texts: *const *const u8,
    lengths: *const usize,
    count: usize,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        if count > 0 && (titles.is_null() || texts.is_null() || lengths.is_null()) {
            return Err(Failure::argument("no sections"));
        }
        let mut sections = Vec::with_capacity(count);
        for i in 0..count {
            let title = optional_text(*titles.add(i), "title")?.map(str::to_string);
            sections.push(DetailSection { title, text: read(*texts.add(i), *lengths.add(i))? });
        }
        Ok(Encoded(encoded::encode(&DetailContent { title: String::new(), sections }.combined())))
    })
}

/// PocketSword's style sheet, the classic one, as JSON (the form `eb_text_blocks` reads).
///
/// # Safety
/// `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_style_sheet_classic(out: *mut EbBuffer) -> i32 {
    answer(out, || Ok(RawJson(StyleSheet::classic().to_json())))
}
