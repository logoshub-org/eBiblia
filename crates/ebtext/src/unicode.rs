// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The classes of code points the parsers ask about, as ScriptureViewer's `CodePoints` answers them: its groups of
//! general categories and the Ideographic property come from tables generated from Swift's own Unicode data
//! (`tools/gen_unicode.swift`), so a code point is classed here as the oracle classes it.

use crate::unicode_tables::{GROUPS, IDEOGRAPHIC};

const PUNCTUATION: u8 = 1;
const SYMBOL: u8 = 2;
const SPACE_SEPARATOR: u8 = 3;
const FORMAT: u8 = 4;
const DECIMAL_DIGIT: u8 = 5;
const OTHER_NUMBER: u8 = 6;

fn group(c: u32) -> u8 {
    match GROUPS.binary_search_by(|&(first, last, _)| {
        if last < c {
            std::cmp::Ordering::Less
        } else if first > c {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    }) {
        Ok(i) => GROUPS[i].2,
        Err(_) => 0,
    }
}

/// Category P (any punctuation).
pub fn is_punctuation(c: u32) -> bool {
    group(c) == PUNCTUATION
}

/// Category S (symbols).
pub fn is_symbol(c: u32) -> bool {
    group(c) == SYMBOL
}

/// Category Zs.
pub fn is_space_separator(c: u32) -> bool {
    group(c) == SPACE_SEPARATOR
}

/// Category Cf (format characters: joiners, direction marks).
pub fn is_format(c: u32) -> bool {
    group(c) == FORMAT
}

/// Category Nd.
pub fn is_decimal_digit(c: u32) -> bool {
    group(c) == DECIMAL_DIGIT
}

/// Category N (Nd, Nl, No).
pub fn is_number(c: u32) -> bool {
    let g = group(c);
    g == DECIMAL_DIGIT || g == OTHER_NUMBER
}

/// The Ideographic property.
pub fn is_ideographic(c: u32) -> bool {
    IDEOGRAPHIC
        .binary_search_by(|&(first, last)| {
            if last < c {
                std::cmp::Ordering::Less
            } else if first > c {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// The White_Space property (what Swift's `Character.isWhitespace` tests).
pub fn is_white_space(c: u32) -> bool {
    matches!(c, 0x09..=0x0D | 0x2000..=0x200A | 0x20 | 0x85 | 0xA0 | 0x1680 | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000)
}

/// Tab or a space separator (Foundation's `CharacterSet.whitespaces`).
pub fn is_horizontal_white_space(c: u32) -> bool {
    c == 0x09 || is_space_separator(c)
}

/// Tab, a space separator, or a line end (LF to CR, NEL, the line and paragraph separators): Foundation's
/// `CharacterSet.whitespacesAndNewlines`.
pub fn is_white_space_or_newline(c: u32) -> bool {
    is_horizontal_white_space(c) || (0x0A..=0x0D).contains(&c) || c == 0x85 || c == 0x2028 || c == 0x2029
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes() {
        assert!(is_punctuation('-' as u32) && is_punctuation('.' as u32) && is_punctuation('\u{2014}' as u32));
        assert!(is_symbol('+' as u32) && is_symbol('$' as u32) && is_symbol('^' as u32));
        assert!(is_space_separator(0x20) && is_space_separator(0xA0) && is_space_separator(0x3000));
        assert!(is_format(0x2060) && is_format(0x200D));
        assert!(is_decimal_digit('7' as u32) && is_number('\u{2167}' as u32) && !is_decimal_digit('\u{2167}' as u32));
        assert!(is_ideographic('\u{4E00}' as u32) && is_ideographic('\u{3007}' as u32) && !is_ideographic('a' as u32));
        assert!(!is_punctuation('a' as u32) && !is_symbol(0x05D0));
    }
}
