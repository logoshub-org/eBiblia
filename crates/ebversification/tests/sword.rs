// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Book names and preferred abbreviations in every locale, for every book of every versification, as SWORD 1.9 gives
//! them, and the references it reads (`tests/fixtures`, made by `tools/make_fixtures.sh`). Offline.

use std::collections::BTreeSet;

use ebversification::{canon::SYSTEMS, locales};

#[test]
fn every_locales_names_and_abbreviations_are_swords() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/books.txt")).unwrap();
    let sword: BTreeSet<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
    let mut ours = BTreeSet::new();
    for locale in locales() {
        for system in SYSTEMS {
            for book in system.books {
                ours.insert(format!(
                    "{} {} {}\t{}",
                    locale.name,
                    book.osis,
                    locale.book_name(book),
                    locale.book_abbrev(book)
                ));
            }
        }
    }
    let ours: BTreeSet<&str> = ours.iter().map(String::as_str).collect();
    let missing: Vec<_> = sword.difference(&ours).take(5).collect();
    let extra: Vec<_> = ours.difference(&sword).take(5).collect();
    assert!(missing.is_empty() && extra.is_empty(), "SWORD's, not ours: {missing:?}\nours, not SWORD's: {extra:?}");
    assert_eq!(sword.len(), 5187);
}

/// FNV-1a 64 of the OSIS ids, each followed by a line feed (as `tools/make_fixtures.sh` hashes SWORD's).
fn fnv(ids: &[String]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for id in ids {
        for b in id.bytes().chain(std::iter::once(b'\n')) {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
    }
    format!("{h:016x}")
}

/// References written for the purpose and taken from public-domain modules, read as SWORD reads them
/// (`verses_as_sword`, its accidents included) in the KJV and the Vulgate: the same verses as SWORD 1.9 gave
/// (`tests/fixtures/references.txt`). The reading the apps get departs from this only in the Quirks `reference.rs` names.
#[test]
fn references_read_as_sword_reads_them() {
    use ebversification::reference::verses_as_sword;
    use ebversification::{system, ENGLISH};
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/references.txt")).unwrap();
    let systems = [system(Some("KJV")).unwrap(), system(Some("Vulg")).unwrap()];
    let mut differ = Vec::new();
    let mut checked = 0;
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        let (reference, expected) = (fields[0], [(fields[1], fields[2]), (fields[3], fields[4])]);
        for (system, (count, hash)) in systems.iter().zip(expected) {
            let ids: Vec<String> =
                verses_as_sword(reference, system, &ENGLISH).iter().map(|v| v.osis(system)).collect();
            if ids.len().to_string() != count || fnv(&ids) != hash {
                differ.push(format!("{} in {}: SWORD {count} verses, ours {}", reference, system.name, ids.len()));
            }
            checked += 1;
        }
    }
    assert!(differ.is_empty(), "{} of {checked} differ:\n{}", differ.len(), differ[..differ.len().min(10)].join("\n"));
    assert_eq!(checked, 2956);
}

/// What is typed for a book, in every locale: the book SWORD finds (`tests/fixtures/book-lookup.txt`). A book's name in
/// full is always that book, though SWORD misses some; the few others are named here.
#[test]
fn every_locales_books_are_found_as_sword_finds_them() {
    use ebversification::{reference::verses, system, Locale};
    // where SWORD's reading is an accident: of a hyphen (mt), a bracket (hu, ja), dots or small letters (bg, fi), and of
    // entries not in capitals, which it finds only as they are written (az, lv)
    const APART: [(&str, &[&str]); 8] = [
        ("az", &["YƏH"]),
        ("bg", &["Иис. Нав."]),
        ("fi", &["1. ki", "2. ki"]),
        ("hu", &["Eszt (kieg)"]),
        ("ja", &["シラ書(集"]),
        ("lv", &["Jon"]),
        ("mt", &["It-T", "It-t", "L-E", "L-G", "L-Għ", "L-Għa", "L-I", "L-e", "L-i", "it-2", "l-1", "l-I"]),
        // Jude's name in English, which SWORD reads as the beginning of Judecători, Judges
        ("ro", &["Jude"]),
    ];
    let system = system(Some("KJVA")).unwrap();
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/book-lookup.txt")).unwrap();
    let (mut checked, mut missed, mut apart, mut differ) = (0, 0, 0, Vec::new());
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        let (locale, typed, named, sword) = (fields[0], fields[1], fields[2], fields[3]);
        let read = verses(&format!("{typed} 1:1"), system, Locale::named(locale).unwrap());
        let ours = match read[..] {
            [v] if (v.chapter, v.verse) == (1, 1) => v.book(system).osis,
            _ => "-",
        };
        checked += 1;
        if named != "-" && ours == named {
            missed += (sword != named) as usize;
        } else if APART.iter().any(|(l, all)| *l == locale && all.contains(&typed)) {
            apart += 1;
            assert_ne!(ours, sword, "{locale} {typed}: no longer apart");
        } else if ours != sword {
            differ.push(format!("{locale} {typed}: SWORD {sword}, ours {ours}"));
        }
    }
    assert!(differ.is_empty(), "{} of {checked} differ:\n{}", differ.len(), differ[..differ.len().min(10)].join("\n"));
    assert_eq!((checked, missed, apart), (15944, 161, 20));
}
