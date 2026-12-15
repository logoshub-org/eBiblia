// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Something to show beside the text, in a detail pane: one or more sections, each a text, made into one text for a view
//! that shows one. Ported from ScriptureViewer 0.6.0's `DetailContent`.

use crate::model::{ordered, Attribute, ScriptureText, Span};
use std::collections::HashMap;

/// A titled section of a detail pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailSection {
    pub title: Option<String>,
    pub text: ScriptureText,
}

/// What a detail pane shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailContent {
    pub title: String,
    pub sections: Vec<DetailSection>,
}

impl DetailContent {
    /// The sections as one text: each section's title, when it has one that is not empty, as a bold line, then its text,
    /// a blank line between sections. Offsets and spans are moved, and note ids made "d1", "d2" … so that none collide;
    /// verses and words are left out, since the pane does not follow verses.
    pub fn combined(&self) -> ScriptureText {
        let mut text = String::new();
        let mut units = 0;
        let mut spans = Vec::new();
        let mut notes = Vec::new();
        for (index, section) in self.sections.iter().enumerate() {
            if index > 0 {
                text += "\n\n";
                units += 2;
            }
            if let Some(title) = section.title.as_deref().filter(|t| !t.is_empty()) {
                let length = title.encode_utf16().count();
                spans.push(Span { start: units, length, attribute: Attribute::Bold });
                text += title;
                text += "\n";
                units += length + 1;
            }
            let shift = units;
            text += &section.text.text;
            units += section.text.utf16_length();
            let mut renamed = HashMap::new();
            for note in &section.text.notes {
                let id = format!("d{}", notes.len() + 1);
                renamed.insert(note.id.as_str(), id.clone());
                notes.push(crate::model::Note { id, ..note.clone() });
            }
            for span in &section.text.spans {
                let attribute = match &span.attribute {
                    Attribute::Footnote(old) => {
                        Attribute::Footnote(renamed.get(old.as_str()).cloned().unwrap_or_else(|| old.clone()))
                    }
                    other => other.clone(),
                };
                spans.push(Span { start: span.start + shift, length: span.length, attribute });
            }
        }
        ScriptureText { text, spans: ordered(spans), notes, ..ScriptureText::default() }
    }
}
