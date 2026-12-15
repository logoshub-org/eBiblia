// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What a tap on the text means, as data: a kind and a key, what else the markup said, and where it happened. The
//! viewer reports it; the host decides what to do about it. The kind is an open string (`kind`), so a Strong's number, a
//! morphology code, a footnote, a verse number or a link travel the same way and a new kind needs no change here.
//! Ported from ScriptureViewer 0.6.0's `TapTarget` and `TapTargetFinding`.

use crate::model::{
    last_starting_at_or_before, Attribute, Language, LexicalData, MorphologyCode, NoteKind, PassageIdentity,
    ScriptureText, Span, StrongsNumber, WordReference,
};
use std::collections::BTreeMap;

/// The kinds the text's own spans give. Open: a host may use any other.
pub mod kind {
    /// A Strong's number: the key is its display form, `G3056` or `H7225`, and `TapTarget::strongs` holds it.
    pub const STRONGS: &str = "strongs";
    /// A morphology code: the key is its token (`robinson:T-NSF`), and `TapTarget::morphology` holds it.
    pub const MORPH: &str = "morph";
    /// A footnote: the key is the note's id (`ScriptureText::notes`).
    pub const FOOTNOTE: &str = "footnote";
    /// A cross-reference note.
    pub const CROSS_REFERENCE: &str = "crossReference";
    /// A reference to scripture: the key is an OSIS or SWORD reference; `work` names the module when the link does.
    pub const SCRIPTURE: &str = "scripture";
    /// A link to another entry (`sword://Work/Key`): `work` and `entry` are in the attributes.
    pub const ENTRY: &str = "entry";
    /// A verse number: the key is the verse.
    pub const VERSE: &str = "verse";
    /// A word with lexical data of its own (`TapTarget::lexical_data`; as text, `lemma` and `morph` in the attributes).
    pub const WORD: &str = "word";
    /// Any other link: the key is the target as written.
    pub const LINK: &str = "link";
}

/// Where in the text a tap fell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TapContext {
    /// The UTF-16 offset tapped.
    pub offset: usize,
    /// The verse the offset lies in, when the text has verses.
    pub verse: Option<u32>,
    /// The word (its index in the verse) the offset lies in, when the text has words.
    pub word_index: Option<usize>,
    /// The chapter the text is, when it says.
    pub passage: Option<PassageIdentity>,
}

impl TapContext {
    /// The durable name of the word tapped.
    pub fn word_reference(&self) -> Option<WordReference> {
        Some(WordReference { passage: self.passage.clone()?, verse: self.verse?, index: self.word_index? })
    }
}

/// What was tapped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TapTarget {
    /// One of `kind`'s, or a host's own.
    pub kind: String,
    pub key: String,
    /// Everything else the markup said: a link's work and entry, a note's text and references; a Strong's number's
    /// `language` ("Greek", "Hebrew"), a morphology code's `scheme`, `code` and `language`, a word's `lemma` and `morph`.
    pub attributes: BTreeMap<String, String>,
    pub context: TapContext,
    /// The Strong's number of a `strongs` target.
    pub strongs: Option<StrongsNumber>,
    /// The morphology code of a `morph` target.
    pub morphology: Option<MorphologyCode>,
    /// The lexical data of a `word` target.
    pub lexical_data: Option<LexicalData>,
}

impl TapTarget {
    /// A target with only a kind, a key and a context.
    pub fn new(kind: &str, key: String, context: TapContext) -> TapTarget {
        TapTarget {
            kind: kind.to_string(),
            key,
            attributes: BTreeMap::new(),
            context,
            strongs: None,
            morphology: None,
            lexical_data: None,
        }
    }

    /// The target for a tap on a Strong's number.
    pub fn for_strongs(number: &StrongsNumber, context: TapContext) -> TapTarget {
        let mut target = TapTarget::new(kind::STRONGS, number.display(), context);
        if let Some(language) = number.language {
            let name = if language == Language::Hebrew { "Hebrew" } else { "Greek" };
            target.attributes.insert("language".into(), name.into());
        }
        target.strongs = Some(number.clone());
        target
    }

    /// The target for a tap on a morphology code.
    pub fn for_morphology(code: &MorphologyCode, context: TapContext) -> TapTarget {
        let mut target = TapTarget::new(kind::MORPH, code.token(), context);
        target.attributes.insert("scheme".into(), code.scheme.name().into());
        target.attributes.insert("code".into(), code.code.clone());
        if let Some(language) = &code.language {
            target.attributes.insert("language".into(), language.clone());
        }
        target.morphology = Some(code.clone());
        target
    }

    /// The target for a tap on a word with lexical data: the key is its first Strong's number, else its first morphology
    /// code, else its first other lemma token.
    pub fn for_word(data: &LexicalData, context: TapContext) -> TapTarget {
        let key = data
            .strongs
            .first()
            .map(StrongsNumber::display)
            .or_else(|| data.morphology.first().map(MorphologyCode::token))
            .or_else(|| data.unrecognised.first().cloned())
            .unwrap_or_default();
        let mut target = TapTarget::new(kind::WORD, key, context);
        if let Some(lemma) = data.lemma_text() {
            target.attributes.insert("lemma".into(), lemma);
        }
        if let Some(morph) = data.morph_text() {
            target.attributes.insert("morph".into(), morph);
        }
        target.lexical_data = Some(data.clone());
        target
    }
}

/// How specific a tappable span is, where several lie together: a marker over a link, a link over a verse number, a
/// verse number over a word. None: a tap does not land on it.
fn rank(attribute: &Attribute) -> Option<u8> {
    match attribute {
        Attribute::Strongs(_) | Attribute::Morph(_) | Attribute::Footnote(_) => Some(4),
        Attribute::Link(_) => Some(3),
        Attribute::VerseNumber(_) => Some(2),
        Attribute::Word(_) => Some(1),
        _ => None,
    }
}

/// A text made ready for taps: for each span, the furthest end a span a tap can land on reaches among it and the spans
/// before it. A tap's search walks back from the last span starting at or before the offset only while that reaches
/// past it, so spans that overlap (a link over words, a word under a marker) are all found without reading every span.
/// For many taps on one text; `ScriptureText::tap_target` makes one for each.
pub struct TapFinder<'a> {
    text: &'a ScriptureText,
    units: usize,
    /// For each span, that furthest end; None where there is none yet.
    reach: Vec<Option<usize>>,
}

impl<'a> TapFinder<'a> {
    pub fn new(text: &'a ScriptureText) -> TapFinder<'a> {
        let mut furthest: Option<usize> = None;
        let reach = text
            .spans
            .iter()
            .map(|span| {
                if span.attribute.is_tappable() {
                    furthest = furthest.max(Some(span.start + span.length));
                }
                furthest
            })
            .collect();
        TapFinder { text, units: text.utf16_length(), reach }
    }

    /// What lies at a UTF-16 offset, or None for ordinary text and offsets outside it. Where several lie together the most
    /// specific wins (`rank`), then the shortest, then the first in the spans' order.
    pub fn at(&self, offset: usize) -> Option<TapTarget> {
        if offset >= self.units {
            return None;
        }
        let spans = &self.text.spans;
        let mut best: Option<(u8, &Span)> = None;
        let mut index = last_starting_at_or_before(offset, spans.len(), |i| spans[i].start);
        while let Some(i) = index {
            if self.reach[i].is_none_or(|reach| reach <= offset) {
                break;
            }
            index = i.checked_sub(1);
            let span = &spans[i];
            if offset >= span.start + span.length {
                continue;
            }
            let Some(rank) = rank(&span.attribute) else { continue };
            // the walk goes backwards, so "<=" lets the first in order win a tie
            if best.is_none_or(|(r, b)| rank > r || (rank == r && span.length <= b.length)) {
                best = Some((rank, span));
            }
        }
        let (_, span) = best?;
        let context = TapContext {
            offset,
            verse: self.verse(offset),
            word_index: self.word_index(offset),
            passage: self.text.identity.clone(),
        };
        Some(match &span.attribute {
            Attribute::Strongs(number) => TapTarget::for_strongs(number, context),
            Attribute::Morph(code) => TapTarget::for_morphology(code, context),
            Attribute::Footnote(id) => footnote(id, self.text, context),
            Attribute::Link(target) => link(target, context),
            Attribute::VerseNumber(verse) => TapTarget::new(kind::VERSE, verse.to_string(), context),
            Attribute::Word(data) => TapTarget::for_word(data, context),
            _ => return None,
        })
    }

    /// The verse at an offset: verse ranges are in start order and do not overlap, so a binary search finds the only one
    /// that could hold it.
    fn verse(&self, offset: usize) -> Option<u32> {
        let verses = &self.text.verses;
        let i = last_starting_at_or_before(offset, verses.len(), |i| verses[i].start)?;
        (offset < verses[i].start + verses[i].length).then_some(verses[i].verse)
    }

    /// The word at an offset, found as the verse is.
    fn word_index(&self, offset: usize) -> Option<usize> {
        let words = &self.text.words;
        let i = last_starting_at_or_before(offset, words.len(), |i| words[i].start)?;
        (offset < words[i].start + words[i].length).then_some(words[i].index)
    }
}

impl ScriptureText {
    /// What lies at a UTF-16 offset (`TapFinder::at`).
    pub fn tap_target(&self, offset: usize) -> Option<TapTarget> {
        TapFinder::new(self).at(offset)
    }
}

/// A footnote's target: a cross-reference when its note is one, with the note's text and references.
fn footnote(id: &str, text: &ScriptureText, context: TapContext) -> TapTarget {
    let note = text.notes.iter().find(|n| n.id == id);
    let kind =
        if note.is_some_and(|n| n.kind == NoteKind::CrossReference) { kind::CROSS_REFERENCE } else { kind::FOOTNOTE };
    let mut target = TapTarget::new(kind, id.to_string(), context);
    if let Some(note) = note {
        if !note.references.is_empty() {
            target.attributes.insert("references".into(), note.references.join(" "));
        }
        target.attributes.insert("text".into(), note.text.clone());
    }
    target
}

/// A link's target: a scripture reference from OSIS (`osis:Work:Ref` or `osis:Ref`) or ThML (`passage:Rom 3:23`), an
/// entry (`sword://Work/Key`, both percent-encoded), or any other link as written.
fn link(target: &str, context: TapContext) -> TapTarget {
    if let Some(rest) = target.strip_prefix("osis:") {
        let mut found = TapTarget::new(kind::SCRIPTURE, rest.to_string(), context);
        if let Some((work, reference)) = rest.split_once(':') {
            found.attributes.insert("work".into(), work.to_string());
            found.key = reference.to_string();
        }
        return found;
    }
    if let Some(reference) = target.strip_prefix("passage:") {
        return TapTarget::new(kind::SCRIPTURE, reference.to_string(), context);
    }
    if let Some((work, key)) = target.strip_prefix("sword://").and_then(entry) {
        let mut found = TapTarget::new(kind::ENTRY, key.clone(), context);
        found.attributes.insert("work".into(), work);
        found.attributes.insert("entry".into(), key);
        return found;
    }
    TapTarget::new(kind::LINK, target.to_string(), context)
}

/// A `sword://` link's work and key, after the scheme: the host, and the path after its "/" (a query or fragment is not
/// part of it), each percent-decoded.
fn entry(rest: &str) -> Option<(String, String)> {
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    let rest = &rest[..end];
    let (host, path) = match rest.find('/') {
        Some(slash) => (&rest[..slash], &rest[slash + 1..]),
        None => (rest, ""),
    };
    Some((percent_decoded(host), percent_decoded(path)))
}

/// `%XX` sequences decoded; the text as it is when one is not valid or the bytes are not UTF-8 (Foundation's
/// `removingPercentEncoding`, which gives nil there).
fn percent_decoded(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = bytes.get(i + 1..i + 3).filter(|h| h.iter().all(u8::is_ascii_hexdigit));
            match hex.and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()) {
                Some(b) => {
                    out.push(b);
                    i += 3;
                    continue;
                }
                None => return s.to_string(),
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}
