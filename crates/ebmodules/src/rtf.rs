// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A conf's RTF-flavoured text (`About`, `Copyright`, `DistributionNotes` ...) as plain text. Ported from PocketSword's
//! iOS `ModuleAboutText.plain(fromRTF:)` (Logos Hub's), so both apps read it the same way.
//!
//! `\par` and `\line` end a line, `\tab` is a tab, `\uNNNN?` is a character (a negative value counts from 65536; a
//! character beyond the BMP is two of them, a surrogate pair; the `?` after is its plain stand-in and dropped), `\'xx` is
//! a byte of Windows-1252; `\\`, `\{` and `\}` are those characters; other control words (`\qc`, `\pard`, `\b`, `\fs24`)
//! and braces are dropped, with the one space that ends a control word. Then white space around each line break goes,
//! three or more line breaks become two, and the ends are trimmed.

use crate::text::windows1252_char;

pub fn plain(rtf: &str) -> String {
    let chars: Vec<char> = rtf.chars().collect();
    let mut out = String::new();
    let mut high_surrogate: Option<u32> = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '{' || c == '}' {
            i += 1;
            continue;
        }
        if c != '\\' {
            out.push(c);
            i += 1;
            continue;
        }
        i += 1;
        let Some(&next) = chars.get(i) else { break };
        if matches!(next, '\\' | '{' | '}') {
            out.push(next);
            i += 1;
            continue;
        }
        if next == '\'' {
            let hex: String = chars.get(i + 1..i + 3).map(|h| h.iter().collect()).unwrap_or_default();
            match u8::from_str_radix(&hex, 16) {
                Ok(byte) if hex.len() == 2 && hex.chars().all(|h| h.is_ascii_hexdigit()) => {
                    out.push(windows1252_char(byte));
                    i += 3;
                }
                _ => i += 1,
            }
            continue;
        }
        let mut word = String::new();
        while i < chars.len() && chars[i].is_ascii_alphabetic() {
            word.push(chars[i]);
            i += 1;
        }
        let mut number = String::new();
        if chars.get(i) == Some(&'-') {
            number.push('-');
            i += 1;
        }
        while i < chars.len() && chars[i].is_ascii_digit() {
            number.push(chars[i]);
            i += 1;
        }
        if chars.get(i) == Some(&' ') {
            i += 1; // the delimiter belongs to the control word
        }
        match word.as_str() {
            "par" | "line" => out.push('\n'),
            "tab" => out.push('\t'),
            "u" => {
                if let Ok(mut value) = number.parse::<i64>() {
                    if value < 0 {
                        value += 65536;
                    }
                    let value = value as u32;
                    if (0xD800..=0xDBFF).contains(&value) {
                        high_surrogate = Some(value);
                    } else if (0xDC00..=0xDFFF).contains(&value) {
                        if let Some(high) = high_surrogate.take() {
                            if let Some(ch) = char::from_u32(0x10000 + ((high - 0xD800) << 10) + (value - 0xDC00)) {
                                out.push(ch);
                            }
                        }
                    } else if let Some(ch) = char::from_u32(value) {
                        out.push(ch);
                    }
                    if chars.get(i) == Some(&'?') {
                        i += 1;
                    }
                }
            }
            _ => {}
        }
    }
    tidy(&out)
}

/// White space around line breaks removed, runs of three or more line breaks made two, the ends trimmed.
fn tidy(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let n = lines.len();
    let mut joined = String::with_capacity(text.len());
    for (k, line) in lines.iter().enumerate() {
        let mut l = *line;
        if k > 0 {
            l = l.trim_start_matches([' ', '\t']);
        }
        if k + 1 < n {
            l = l.trim_end_matches([' ', '\t']);
        }
        if k > 0 {
            joined.push('\n');
        }
        joined.push_str(l);
    }
    let mut out = String::with_capacity(joined.len());
    let mut breaks = 0;
    for c in joined.chars() {
        if c == '\n' {
            breaks += 1;
            if breaks <= 2 {
                out.push(c);
            }
        } else {
            breaks = 0;
            out.push(c);
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::plain;

    // the iOS app's tests (ModuleAboutTextTests)
    #[test]
    fn paragraphs_and_formatting_words() {
        assert_eq!(
            plain("\\qc Strong's Bible Dictionary \\par Dictionaries of Hebrew \\pard\\par For a hundred years"),
            "Strong's Bible Dictionary\nDictionaries of Hebrew\nFor a hundred years"
        );
        assert_eq!(plain("One\\par\\par\\par\\par Two"), "One\n\nTwo");
    }

    #[test]
    fn unicode_escapes_become_their_characters() {
        assert_eq!(plain("a \\u8212? b"), "a \u{2014} b");
        assert_eq!(plain("\\u-10179?\\u-8704?"), "\u{1F600}");
        assert_eq!(plain("caf\\'e9"), "caf\u{e9}");
        assert_eq!(plain("{\\b bold} text\\fs24 here"), "bold texthere");
    }

    #[test]
    fn escapes_tabs_and_odd_input() {
        assert_eq!(plain("a\\\\b \\{c\\} d\\tab e"), "a\\b {c} d\te");
        assert_eq!(plain("bad \\'zz end"), "bad zz end");
        assert_eq!(plain("trailing \\"), "trailing");
        assert_eq!(plain("  \\par  x  \\line  y  "), "x\ny");
        assert_eq!(plain("\\u-?x"), "?x", "not a number: the stand-in stays");
    }

    #[test]
    fn a_real_about() {
        let about = "The Book of Jubilees \\par\\pard  \\par\\pard [Notes are not included.]  \\par\\pard Credits: \\par\\pard From R.H. Charles";
        assert_eq!(plain(about), "The Book of Jubilees\n\n[Notes are not included.]\nCredits:\nFrom R.H. Charles");
    }
}
