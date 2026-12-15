// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The text as JSON, both ways: for a provider that writes JSON rather than encoded text, and for a host that keeps a
//! text. The form is ScriptureViewer's (its `ScriptureTextModel.md`, "JSON"; ported from its 0.6.0 `Codable`):
//!
//! ```json
//! {"text": "1In the beginning",
//!  "spans": [{"start": 0, "length": 1, "kind": "verseNumber", "verse": 1}],
//!  "verses": [{"verse": 1, "start": 0, "length": 17, "lastVerse": 2, "label": "1a"}],
//!  "notes": [{"id": "n1", "text": "Or, said.", "references": ["Gen.1.1"], "kind": "footnote"}],
//!  "words": [{"verse": 1, "index": 0, "start": 1, "length": 2}],
//!  "identity": {"work": "KJV", "versification": "KJV", "book": "Gen", "chapter": 1}}
//! ```
//!
//! A span is flat: its start, length and `kind` (`Attribute::kind_name`), and the one value its kind carries: `role` (a
//! block's, by name), `verse`, `number` (a Strong's number: `{"language": "hebrew", "number": 7225, "suffix": "a"}`),
//! `code` (a morphology code: `{"scheme": "robinson", "code": "N-NSF", "language": "He"}`), `lexical` (a word's:
//! `{"strongs": […], "morphology": […], "unrecognised": […]}`, each left out when empty), `id` (a footnote's), `target` (a
//! link's) or `gloss` (a ruby's). Reading, only `text` is required; `references` and `kind` of a note, `lastVerse` and
//! `label` of a verse, `chapter` of the identity, a word's `lexical` and a Strong's number's `language` and `suffix` may be
//! left out, and keys no reader knows are ignored. A span of a kind this reader does not know, or a block of a role it
//! does not know, is left out, so its text shows plain. Offsets, lengths and numbers are whole numbers, none negative.

use crate::model::{
    Attribute, Language, LexicalData, MorphologyCode, Note, NoteKind, ParagraphRole, PassageIdentity, Scheme,
    ScriptureText, Span, StrongsNumber, VerseRange, WordAnchor,
};
use crate::tap::{TapContext, TapTarget};
use serde_json::{json, Map, Value};

/// JSON that is not a text, with what is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonError(pub String);

impl std::fmt::Display for JsonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for JsonError {}

impl ScriptureText {
    /// The text as JSON, in the form `from_json` reads.
    pub fn to_json(&self) -> String {
        let mut object = Map::new();
        object.insert("text".into(), json!(self.text));
        object.insert("spans".into(), Value::Array(self.spans.iter().map(span).collect()));
        object.insert("verses".into(), Value::Array(self.verses.iter().map(verse).collect()));
        object.insert("notes".into(), Value::Array(self.notes.iter().map(note).collect()));
        object.insert(
            "words".into(),
            Value::Array(
                self.words
                    .iter()
                    .map(|w| json!({"verse": w.verse, "index": w.index, "start": w.start, "length": w.length}))
                    .collect(),
            ),
        );
        if let Some(i) = &self.identity {
            object.insert("identity".into(), identity(i));
        }
        Value::Object(object).to_string()
    }

    /// A text from JSON (the module's form), its spans, verses and words put in the model's order.
    pub fn from_json(json: &str) -> Result<ScriptureText, JsonError> {
        let value: Value = serde_json::from_str(json).map_err(|e| JsonError(e.to_string()))?;
        let o = Object::of(&value, "the text")?;
        let mut spans = Vec::new();
        for entry in o.array("spans")? {
            if let Some(span) = read_span(entry)? {
                spans.push(span);
            }
        }
        let verses = o.array("verses")?.iter().map(read_verse).collect::<Result<_, _>>()?;
        let notes = o.array("notes")?.iter().map(read_note).collect::<Result<_, _>>()?;
        let words = o
            .array("words")?
            .iter()
            .map(|w| {
                let w = Object::of(w, "a word")?;
                Ok(WordAnchor {
                    verse: w.number("verse")?,
                    index: w.number("index")?,
                    start: w.number("start")?,
                    length: w.number("length")?,
                })
            })
            .collect::<Result<_, JsonError>>()?;
        let mut text = ScriptureText::new(o.string("text")?, spans, verses, notes, words);
        text.identity = o.optional("identity").map(read_identity).transpose()?;
        Ok(text)
    }
}

fn span(s: &Span) -> Value {
    let mut o = Map::new();
    o.insert("start".into(), json!(s.start));
    o.insert("length".into(), json!(s.length));
    o.insert("kind".into(), json!(s.attribute.kind_name()));
    let value = match &s.attribute {
        Attribute::Block(role) => Some(("role", json!(role.name()))),
        Attribute::VerseNumber(verse) => Some(("verse", json!(verse))),
        Attribute::Strongs(number) => Some(("number", strongs(number))),
        Attribute::Morph(code) => Some(("code", morph(code))),
        Attribute::Word(data) => Some(("lexical", lexical(data))),
        Attribute::Footnote(id) => Some(("id", json!(id))),
        Attribute::Link(target) => Some(("target", json!(target))),
        Attribute::Ruby(gloss) => Some(("gloss", json!(gloss))),
        _ => None,
    };
    if let Some((key, value)) = value {
        o.insert(key.into(), value);
    }
    Value::Object(o)
}

/// A passage's identity in this form: `{"work", "versification", "book", "chapter"}`, the chapter left out when there is
/// none.
pub fn identity(i: &PassageIdentity) -> Value {
    let mut o = Map::new();
    o.insert("work".into(), json!(i.work));
    o.insert("versification".into(), json!(i.versification));
    o.insert("book".into(), json!(i.book));
    if let Some(chapter) = i.chapter {
        o.insert("chapter".into(), json!(chapter));
    }
    Value::Object(o)
}

fn read_identity(value: &Value) -> Result<PassageIdentity, JsonError> {
    let i = Object::of(value, "the identity")?;
    Ok(PassageIdentity {
        work: i.string("work")?,
        versification: i.string("versification")?,
        book: i.string("book")?,
        chapter: i.optional_number("chapter")?,
    })
}

/// What a tap landed on, in this form: `{"kind", "key", "attributes": {…}, "context": {"offset", "verse", "wordIndex",
/// "passage": identity}, "strongs": number, "morphology": code, "lexicalData": lexical}`, a missing value null.
pub fn tap_target(target: &TapTarget) -> Value {
    let c = &target.context;
    let context = json!({
        "offset": c.offset,
        "verse": c.verse,
        "wordIndex": c.word_index,
        "passage": c.passage.as_ref().map(identity),
    });
    json!({
        "kind": target.kind,
        "key": target.key,
        "attributes": target.attributes,
        "context": context,
        "strongs": target.strongs.as_ref().map(strongs),
        "morphology": target.morphology.as_ref().map(morph),
        "lexicalData": target.lexical_data.as_ref().map(lexical),
    })
}

/// A tap target from this form, as `tap_target` writes it or a host makes one by hand: only `kind` and `key` are
/// required; `attributes` (strings), `context` (its `offset` 0 when missing) and the rest may be left out or null.
pub fn read_tap_target(value: &Value) -> Result<TapTarget, JsonError> {
    let o = Object::of(value, "a tap target")?;
    let mut attributes = std::collections::BTreeMap::new();
    for (key, value) in o.object("attributes").into_iter().flatten() {
        if !value.is_null() {
            attributes.insert(key.clone(), as_string(value, key)?);
        }
    }
    let context = match o.optional("context") {
        None => TapContext::default(),
        Some(c) => {
            let c = Object::of(c, "a tap's context")?;
            TapContext {
                offset: c.optional_number("offset")?.unwrap_or(0),
                verse: c.optional_number("verse")?,
                word_index: c.optional_number("wordIndex")?,
                passage: c.optional("passage").map(read_identity).transpose()?,
            }
        }
    };
    Ok(TapTarget {
        kind: o.string("kind")?,
        key: o.string("key")?,
        attributes,
        context,
        strongs: o.optional("strongs").map(read_strongs).transpose()?,
        morphology: o.optional("morphology").map(read_morph).transpose()?,
        lexical_data: o.optional("lexicalData").map(read_lexical).transpose()?,
    })
}

/// A Strong's number in this form: `{"language": "hebrew", "number": 7225, "suffix": "a"}`.
pub fn strongs(n: &StrongsNumber) -> Value {
    let mut o = Map::new();
    if let Some(language) = n.language {
        o.insert("language".into(), json!(if language == Language::Hebrew { "hebrew" } else { "greek" }));
    }
    o.insert("number".into(), json!(n.number));
    if let Some(suffix) = &n.suffix {
        o.insert("suffix".into(), json!(suffix));
    }
    Value::Object(o)
}

/// A morphology code in this form: `{"scheme": "robinson", "code": "N-NSF", "language": "He"}`.
pub fn morph(m: &MorphologyCode) -> Value {
    let mut o = Map::new();
    o.insert("scheme".into(), json!(m.scheme.name()));
    o.insert("code".into(), json!(m.code));
    if let Some(language) = &m.language {
        o.insert("language".into(), json!(language));
    }
    Value::Object(o)
}

/// A word's lexical data in this form: `{"strongs": […], "morphology": […], "unrecognised": […]}`, each left out when
/// empty.
pub fn lexical(d: &LexicalData) -> Value {
    let mut o = Map::new();
    if !d.strongs.is_empty() {
        o.insert("strongs".into(), Value::Array(d.strongs.iter().map(strongs).collect()));
    }
    if !d.morphology.is_empty() {
        o.insert("morphology".into(), Value::Array(d.morphology.iter().map(morph).collect()));
    }
    if !d.unrecognised.is_empty() {
        o.insert("unrecognised".into(), json!(d.unrecognised));
    }
    Value::Object(o)
}

fn verse(v: &VerseRange) -> Value {
    let mut o = Map::new();
    o.insert("verse".into(), json!(v.verse));
    o.insert("start".into(), json!(v.start));
    o.insert("length".into(), json!(v.length));
    if let Some(last) = v.last_verse {
        o.insert("lastVerse".into(), json!(last));
    }
    if let Some(label) = &v.label {
        o.insert("label".into(), json!(label));
    }
    Value::Object(o)
}

fn note(n: &Note) -> Value {
    let kind = if n.kind == NoteKind::CrossReference { "crossReference" } else { "footnote" };
    json!({"id": n.id, "text": n.text, "references": n.references, "kind": kind})
}

/// A span, or None for a kind (or a block's role) this reader does not know.
fn read_span(value: &Value) -> Result<Option<Span>, JsonError> {
    let o = Object::of(value, "a span")?;
    let (start, length) = (o.number("start")?, o.number("length")?);
    let attribute = match o.string("kind")?.as_str() {
        "block" => ParagraphRole::named(&o.string("role")?).map(Attribute::Block),
        "verseNumber" => Some(Attribute::VerseNumber(o.number("verse")?)),
        "redLetter" => Some(Attribute::RedLetter),
        "small" => Some(Attribute::Small),
        "bold" => Some(Attribute::Bold),
        "italic" => Some(Attribute::Italic),
        "strongs" => Some(Attribute::Strongs(read_strongs(o.required("number")?)?)),
        "morph" => Some(Attribute::Morph(read_morph(o.required("code")?)?)),
        "word" => Some(Attribute::Word(match o.optional("lexical") {
            Some(data) => read_lexical(data)?,
            None => LexicalData::default(),
        })),
        "footnote" => Some(Attribute::Footnote(o.string("id")?)),
        "link" => Some(Attribute::Link(o.string("target")?)),
        "divineName" => Some(Attribute::DivineName),
        "superscript" => Some(Attribute::Superscript),
        "ruby" => Some(Attribute::Ruby(o.string("gloss")?)),
        _ => None,
    };
    Ok(attribute.map(|attribute| Span { start, length, attribute }))
}

fn read_strongs(value: &Value) -> Result<StrongsNumber, JsonError> {
    let o = Object::of(value, "a Strong's number")?;
    let language = match o.optional_string("language")?.as_deref() {
        None => None,
        Some("greek") => Some(Language::Greek),
        Some("hebrew") => Some(Language::Hebrew),
        Some(other) => return Err(JsonError(format!("a Strong's number's language is greek or hebrew, not {other}"))),
    };
    let suffix = o.optional_string("suffix")?.filter(|s| !s.is_empty());
    Ok(StrongsNumber { language, number: o.number("number")?, suffix })
}

fn read_morph(value: &Value) -> Result<MorphologyCode, JsonError> {
    let o = Object::of(value, "a morphology code")?;
    let scheme = Scheme::from_name(&o.optional_string("scheme")?.unwrap_or_default());
    Ok(MorphologyCode::new(scheme, o.string("code")?, o.optional_string("language")?))
}

fn read_lexical(value: &Value) -> Result<LexicalData, JsonError> {
    let o = Object::of(value, "a word's lexical data")?;
    Ok(LexicalData {
        strongs: o.array("strongs")?.iter().map(read_strongs).collect::<Result<_, _>>()?,
        morphology: o.array("morphology")?.iter().map(read_morph).collect::<Result<_, _>>()?,
        unrecognised: o
            .array("unrecognised")?
            .iter()
            .map(|u| as_string(u, "unrecognised"))
            .collect::<Result<_, _>>()?,
    })
}

/// A verse range as written: a bridge's `lastVerse` is kept even when it is not after `verse` (validation tells it).
fn read_verse(value: &Value) -> Result<VerseRange, JsonError> {
    let o = Object::of(value, "a verse")?;
    Ok(VerseRange {
        verse: o.number("verse")?,
        start: o.number("start")?,
        length: o.number("length")?,
        last_verse: o.optional_number("lastVerse")?,
        label: o.optional_string("label")?,
    })
}

fn read_note(value: &Value) -> Result<Note, JsonError> {
    let o = Object::of(value, "a note")?;
    let kind = match o.optional_string("kind")?.as_deref() {
        None | Some("footnote") => NoteKind::Footnote,
        Some("crossReference") => NoteKind::CrossReference,
        Some(other) => return Err(JsonError(format!("a note's kind is footnote or crossReference, not {other}"))),
    };
    Ok(Note {
        id: o.string("id")?,
        text: o.string("text")?,
        references: o.array("references")?.iter().map(|r| as_string(r, "references")).collect::<Result<_, _>>()?,
        kind,
    })
}

fn as_string(value: &Value, key: &str) -> Result<String, JsonError> {
    value.as_str().map(str::to_string).ok_or_else(|| JsonError(format!("{key}: not a string")))
}

/// A JSON object being read, named for the messages; a key whose value is null counts as absent.
pub(crate) struct Object<'a> {
    map: &'a Map<String, Value>,
    what: &'static str,
}

impl<'a> Object<'a> {
    pub(crate) fn of(value: &'a Value, what: &'static str) -> Result<Object<'a>, JsonError> {
        value.as_object().map(|map| Object { map, what }).ok_or_else(|| JsonError(format!("{what}: not an object")))
    }

    pub(crate) fn optional(&self, key: &str) -> Option<&'a Value> {
        self.map.get(key).filter(|v| !v.is_null())
    }

    pub(crate) fn required(&self, key: &str) -> Result<&'a Value, JsonError> {
        self.optional(key).ok_or_else(|| JsonError(format!("{}: no {key}", self.what)))
    }

    pub(crate) fn string(&self, key: &str) -> Result<String, JsonError> {
        self.optional_string(key)?.ok_or_else(|| JsonError(format!("{}: no {key}", self.what)))
    }

    pub(crate) fn optional_string(&self, key: &str) -> Result<Option<String>, JsonError> {
        self.optional(key).map(|v| as_string(v, key).map_err(|e| JsonError(format!("{}: {e}", self.what)))).transpose()
    }

    /// A whole number, not negative, that fits in `T`.
    pub(crate) fn number<T: TryFrom<u64>>(&self, key: &str) -> Result<T, JsonError> {
        self.optional_number(key)?.ok_or_else(|| JsonError(format!("{}: no {key}", self.what)))
    }

    pub(crate) fn optional_number<T: TryFrom<u64>>(&self, key: &str) -> Result<Option<T>, JsonError> {
        let Some(value) = self.optional(key) else { return Ok(None) };
        value
            .as_u64()
            .and_then(|n| T::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| JsonError(format!("{}: {key} is not a whole number in range: {value}", self.what)))
    }

    pub(crate) fn float(&self, key: &str) -> Result<f64, JsonError> {
        self.optional_float(key)?.ok_or_else(|| JsonError(format!("{}: no {key}", self.what)))
    }

    pub(crate) fn optional_float(&self, key: &str) -> Result<Option<f64>, JsonError> {
        let Some(value) = self.optional(key) else { return Ok(None) };
        value.as_f64().map(Some).ok_or_else(|| JsonError(format!("{}: {key} is not a number", self.what)))
    }

    pub(crate) fn boolean(&self, key: &str) -> Result<bool, JsonError> {
        self.required(key)?.as_bool().ok_or_else(|| JsonError(format!("{}: {key} is not true or false", self.what)))
    }

    /// An array, empty when the key is absent.
    pub(crate) fn array(&self, key: &str) -> Result<&'a [Value], JsonError> {
        match self.optional(key) {
            None => Ok(&[]),
            Some(v) => {
                v.as_array().map(Vec::as_slice).ok_or_else(|| JsonError(format!("{}: {key} is not a list", self.what)))
            }
        }
    }

    pub(crate) fn object(&self, key: &str) -> Option<&'a Map<String, Value>> {
        self.optional(key).and_then(Value::as_object)
    }
}
