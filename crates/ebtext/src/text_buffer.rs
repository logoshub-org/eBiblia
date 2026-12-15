// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Text that grows at its end, measured in UTF-16 code units (the model's offsets).

use crate::unicode;

#[derive(Default)]
pub(crate) struct TextBuffer {
    units: Vec<u16>,
}

impl TextBuffer {
    pub fn len(&self) -> usize {
        self.units.len()
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    pub fn append(&mut self, s: &str) {
        self.units.extend(s.encode_utf16());
    }

    pub fn unit(&self, offset: usize) -> Option<u16> {
        self.units.get(offset).copied()
    }

    pub fn last_unit(&self) -> Option<u16> {
        self.units.last().copied()
    }

    pub fn has_suffix(&self, suffix: &[u16]) -> bool {
        self.units.ends_with(suffix)
    }

    /// The text between two offsets, clamped to the text.
    pub fn substring(&self, start: usize, end: usize) -> String {
        let from = start.min(self.units.len());
        let to = end.min(self.units.len()).max(from);
        String::from_utf16_lossy(&self.units[from..to])
    }

    /// Removes ASCII units from the end while `drop` says so.
    pub fn drop_trailing(&mut self, drop: impl Fn(u16) -> bool) {
        while let Some(&last) = self.units.last() {
            if last < 0x80 && drop(last) {
                self.units.pop();
            } else {
                break;
            }
        }
    }
}

impl std::fmt::Display for TextBuffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&String::from_utf16_lossy(&self.units))
    }
}

/// `s` without leading and trailing tabs and space separators.
pub(crate) fn trimmed_horizontal(s: &str) -> String {
    s.trim_matches(|c: char| unicode::is_horizontal_white_space(c as u32)).to_string()
}
