// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Enciphers an uncompressed module in place, entry by entry, as SWORD deciphers it (see `cipher`): for test fixtures
//! only, since SWORD's importers leave an uncompressed module's text as it is even when given a key.
//!   rawtext  <folder>  each entry of ot and nt (indexed by ot.vss, nt.vss)
//!   rawld    <base>    each entry's text after its key's line, in <base>.dat (indexed by <base>.idx, 6-byte records)
//!   rawld4   <base>    the same with 8-byte records
//! A dictionary's links (`@LINK`) stay as they are; SWORD follows them before deciphering.
//!
//! usage: encipher_raw rawtext|rawld|rawld4 <path> <key>

use ebsword::cipher::Sapphire;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        eprintln!("usage: encipher_raw rawtext|rawld|rawld4 <path> <key>");
        std::process::exit(2);
    }
    let cipher = Sapphire::new(args[3].as_bytes()).expect("an empty key");
    let path = &args[2];
    let count = match args[1].as_str() {
        "rawtext" => ["ot", "nt"]
            .iter()
            .map(|t| encipher(&cipher, &format!("{path}/{t}.vss"), &format!("{path}/{t}"), 6, false))
            .sum(),
        "rawld" => encipher(&cipher, &format!("{path}.idx"), &format!("{path}.dat"), 6, true),
        "rawld4" => encipher(&cipher, &format!("{path}.idx"), &format!("{path}.dat"), 8, true),
        other => {
            eprintln!("unknown kind {other}");
            std::process::exit(2);
        }
    };
    eprintln!("{count} entries enciphered");
}

/// Each entry the index names, enciphered in place (for a dictionary, only the text after the key's line feed, and not
/// a link); the number enciphered.
fn encipher(cipher: &Sapphire, index: &str, data: &str, record: usize, keyed: bool) -> usize {
    let Ok(idx) = std::fs::read(index) else { return 0 };
    let mut bytes = std::fs::read(data).expect("the data file");
    let mut count = 0;
    for r in idx.chunks_exact(record) {
        let start = u32::from_le_bytes([r[0], r[1], r[2], r[3]]) as usize;
        let size = match record {
            6 => u16::from_le_bytes([r[4], r[5]]) as usize,
            _ => u32::from_le_bytes([r[4], r[5], r[6], r[7]]) as usize,
        };
        let Some(entry) = bytes.get_mut(start..start + size) else { continue };
        let text = if keyed {
            match entry.iter().position(|&b| b == b'\n') {
                Some(nl) => &mut entry[nl + 1..],
                None => continue,
            }
        } else {
            entry
        };
        if text.is_empty() || (keyed && text.starts_with(b"@LINK")) {
            continue;
        }
        cipher.encipher(text);
        count += 1;
    }
    std::fs::write(data, &bytes).expect("writing the data file");
    count
}
