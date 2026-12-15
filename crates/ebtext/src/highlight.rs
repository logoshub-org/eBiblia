// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Highlights as data: the host says what is marked and how it is named; the viewer decides how a style looks. A
//! highlight never changes the text or its offsets, so it is added and removed without making the text again. Two things
//! are marked: a bookmarked verse (in its folder's colour, the reader's choice) and the words a search found, whose ranges
//! the host gives. Ported from ScriptureViewer 0.6.0's `Highlight`.

use crate::model::ScriptureText;

/// How a highlight is named: `name` says what it is ("search", "bookmark"); `colour` is set only where the reader chose
/// one (a bookmark folder's `#RRGGBB`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HighlightStyle {
    pub name: String,
    pub colour: Option<String>,
}

impl HighlightStyle {
    /// What a search found.
    pub fn search() -> HighlightStyle {
        HighlightStyle { name: "search".into(), colour: None }
    }

    /// A bookmarked verse, in its folder's colour.
    pub fn bookmark(colour: Option<&str>) -> HighlightStyle {
        HighlightStyle { name: "bookmark".into(), colour: colour.map(str::to_string) }
    }
}

/// What a highlight marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HighlightTarget {
    /// A verse: its number and its text.
    Verse(u32),
    /// A range of UTF-16 offsets in the text shown (what a search found, which is not saved).
    Range { start: i64, length: i64 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Highlight {
    pub target: HighlightTarget,
    pub style: HighlightStyle,
}

/// A highlight resolved against one text: where to paint, in UTF-16 offsets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedHighlight {
    pub start: usize,
    pub length: usize,
    pub style: HighlightStyle,
}

impl ScriptureText {
    /// The ranges to paint for `highlights`, in their order. A verse is painted from its number to its end, so it reads
    /// as one marked piece; a verse of a bridge paints the bridge, and a verse in parts (14a, 14b) every part. A verse the
    /// text does not hold, and a range not wholly inside the text or empty, paint nothing.
    pub fn resolve(&self, highlights: &[Highlight]) -> Vec<ResolvedHighlight> {
        let units: Vec<u16> = self.text.encode_utf16().collect();
        let mut out = Vec::new();
        for highlight in highlights {
            match highlight.target {
                HighlightTarget::Verse(number) => {
                    for verse in self.verses.iter().filter(|v| v.contains(number)) {
                        let end = verse.start + verse.length;
                        // from the verse number, which starts where the verse does; a break or space before it is not
                        // painted
                        let mut start = verse.start;
                        while start < end && units.get(start).is_some_and(|&u| u == 0x20 || u == 0x0A) {
                            start += 1;
                        }
                        if end > start {
                            out.push(ResolvedHighlight { start, length: end - start, style: highlight.style.clone() });
                        }
                    }
                }
                HighlightTarget::Range { start, length } => {
                    if start < 0 || length <= 0 || start.saturating_add(length) > units.len() as i64 {
                        continue;
                    }
                    let (start, length) = (start as usize, length as usize);
                    out.push(ResolvedHighlight { start, length, style: highlight.style.clone() });
                }
            }
        }
        out
    }
}
