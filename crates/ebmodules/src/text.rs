// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Text as SWORD modules hold it: UTF-8, or (in older confs and modules) Windows-1252.

/// Windows-1252's 0x80–0x9F: curly quotes, dashes and the like. The five bytes it leaves undefined (0x81, 0x8D, 0x8F,
/// 0x90, 0x9D) stand for themselves, as the C1 controls of Latin-1.
const HIGH: [char; 32] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{02C6}',
    '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}',
    '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}',
    '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
];

/// One byte of Windows-1252 as a character.
pub fn windows1252_char(byte: u8) -> char {
    match byte {
        0x80..=0x9F => HIGH[(byte - 0x80) as usize],
        _ => byte as char,
    }
}

/// Bytes of Windows-1252 as UTF-8, appended to `out`.
pub fn windows1252_to_utf8(bytes: &[u8], out: &mut Vec<u8>) {
    let mut buf = [0u8; 4];
    for &b in bytes {
        if b < 0x80 {
            out.push(b);
        } else {
            out.extend_from_slice(windows1252_char(b).encode_utf8(&mut buf).as_bytes());
        }
    }
}

/// Bytes as text: as they are when they are valid UTF-8, otherwise as Windows-1252 (as SwordKit decoded a module's
/// description).
pub fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| windows1252_char(b)).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_stays_and_anything_else_is_windows_1252() {
        assert_eq!(decode("café".as_bytes()), "café");
        assert_eq!(decode(b"caf\xe9 \x93q\x94"), "café \u{201C}q\u{201D}");
        assert_eq!(decode(b"\x81\x8d\x8f\x90\x9d"), "\u{81}\u{8D}\u{8F}\u{90}\u{9D}");
        let mut out = Vec::new();
        windows1252_to_utf8(b"a\x80b", &mut out);
        assert_eq!(out, "a\u{20AC}b".as_bytes());
    }
}
