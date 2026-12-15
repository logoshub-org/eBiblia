// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The books USFM names by a three-letter code, in Paratext's order: what a USFM Bible's files hold is one of these. Not a
//! versification: a USFM Bible's chapters and verses are those its files have, and the system it follows is the nearest of
//! SWORD's (`system::nearest`).

use crate::system::Testament;

/// A book by its USFM code, with the OSIS id eBiblia uses everywhere else and its English name (SWORD's, where SWORD
/// has the book, so a USFM Bible and a SWORD module name a book alike; USFM's for the books SWORD does not have).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsfmBook {
    /// The three-letter code ("GEN", "1SA").
    pub code: &'static str,
    pub osis: &'static str,
    pub name: &'static str,
    pub testament: Testament,
}

impl UsfmBook {
    /// The book with this code, in any case.
    pub fn by_code(code: &str) -> Option<&'static UsfmBook> {
        let code = code.to_uppercase();
        BOOKS.iter().find(|b| b.code == code)
    }

    /// The book with this OSIS id.
    pub fn by_osis(osis: &str) -> Option<&'static UsfmBook> {
        BOOKS.iter().find(|b| b.osis == osis)
    }

    /// Its place in Paratext's order.
    pub fn order(&self) -> usize {
        BOOKS.iter().position(|b| b.code == self.code).unwrap_or(usize::MAX)
    }
}

const fn ot(code: &'static str, osis: &'static str, name: &'static str) -> UsfmBook {
    UsfmBook { code, osis, name, testament: Testament::Old }
}

const fn nt(code: &'static str, osis: &'static str, name: &'static str) -> UsfmBook {
    UsfmBook { code, osis, name, testament: Testament::New }
}

/// The books in Paratext's order (its book numbering, which eBible's file names follow): the 66, then the deuterocanon,
/// the other books the standard versifications use, and the rest of USFM's books (the Syriac and Ethiopian Bibles').
pub static BOOKS: &[UsfmBook] = &[
    ot("GEN", "Gen", "Genesis"),
    ot("EXO", "Exod", "Exodus"),
    ot("LEV", "Lev", "Leviticus"),
    ot("NUM", "Num", "Numbers"),
    ot("DEU", "Deut", "Deuteronomy"),
    ot("JOS", "Josh", "Joshua"),
    ot("JDG", "Judg", "Judges"),
    ot("RUT", "Ruth", "Ruth"),
    ot("1SA", "1Sam", "I Samuel"),
    ot("2SA", "2Sam", "II Samuel"),
    ot("1KI", "1Kgs", "I Kings"),
    ot("2KI", "2Kgs", "II Kings"),
    ot("1CH", "1Chr", "I Chronicles"),
    ot("2CH", "2Chr", "II Chronicles"),
    ot("EZR", "Ezra", "Ezra"),
    ot("NEH", "Neh", "Nehemiah"),
    ot("EST", "Esth", "Esther"),
    ot("JOB", "Job", "Job"),
    ot("PSA", "Ps", "Psalms"),
    ot("PRO", "Prov", "Proverbs"),
    ot("ECC", "Eccl", "Ecclesiastes"),
    ot("SNG", "Song", "Song of Solomon"),
    ot("ISA", "Isa", "Isaiah"),
    ot("JER", "Jer", "Jeremiah"),
    ot("LAM", "Lam", "Lamentations"),
    ot("EZK", "Ezek", "Ezekiel"),
    ot("DAN", "Dan", "Daniel"),
    ot("HOS", "Hos", "Hosea"),
    ot("JOL", "Joel", "Joel"),
    ot("AMO", "Amos", "Amos"),
    ot("OBA", "Obad", "Obadiah"),
    ot("JON", "Jonah", "Jonah"),
    ot("MIC", "Mic", "Micah"),
    ot("NAM", "Nah", "Nahum"),
    ot("HAB", "Hab", "Habakkuk"),
    ot("ZEP", "Zeph", "Zephaniah"),
    ot("HAG", "Hag", "Haggai"),
    ot("ZEC", "Zech", "Zechariah"),
    ot("MAL", "Mal", "Malachi"),
    nt("MAT", "Matt", "Matthew"),
    nt("MRK", "Mark", "Mark"),
    nt("LUK", "Luke", "Luke"),
    nt("JHN", "John", "John"),
    nt("ACT", "Acts", "Acts"),
    nt("ROM", "Rom", "Romans"),
    nt("1CO", "1Cor", "I Corinthians"),
    nt("2CO", "2Cor", "II Corinthians"),
    nt("GAL", "Gal", "Galatians"),
    nt("EPH", "Eph", "Ephesians"),
    nt("PHP", "Phil", "Philippians"),
    nt("COL", "Col", "Colossians"),
    nt("1TH", "1Thess", "I Thessalonians"),
    nt("2TH", "2Thess", "II Thessalonians"),
    nt("1TI", "1Tim", "I Timothy"),
    nt("2TI", "2Tim", "II Timothy"),
    nt("TIT", "Titus", "Titus"),
    nt("PHM", "Phlm", "Philemon"),
    nt("HEB", "Heb", "Hebrews"),
    nt("JAS", "Jas", "James"),
    nt("1PE", "1Pet", "I Peter"),
    nt("2PE", "2Pet", "II Peter"),
    nt("1JN", "1John", "I John"),
    nt("2JN", "2John", "II John"),
    nt("3JN", "3John", "III John"),
    nt("JUD", "Jude", "Jude"),
    nt("REV", "Rev", "Revelation of John"),
    ot("TOB", "Tob", "Tobit"),
    ot("JDT", "Jdt", "Judith"),
    ot("ESG", "EsthGr", "Esther (Greek)"),
    ot("WIS", "Wis", "Wisdom"),
    ot("SIR", "Sir", "Sirach"),
    ot("BAR", "Bar", "Baruch"),
    ot("LJE", "EpJer", "Epistle of Jeremiah"),
    ot("S3Y", "PrAzar", "Prayer of Azariah"),
    ot("SUS", "Sus", "Susanna"),
    ot("BEL", "Bel", "Bel and the Dragon"),
    ot("1MA", "1Macc", "I Maccabees"),
    ot("2MA", "2Macc", "II Maccabees"),
    ot("3MA", "3Macc", "III Maccabees"),
    ot("4MA", "4Macc", "IV Maccabees"),
    ot("1ES", "1Esd", "I Esdras"),
    ot("2ES", "2Esd", "II Esdras"),
    ot("MAN", "PrMan", "Prayer of Manasses"),
    ot("PS2", "AddPs", "Additional Psalm"),
    ot("ODA", "Odes", "Odes"),
    ot("PSS", "PssSol", "Psalms of Solomon"),
    ot("JSA", "JoshA", "Joshua A"),
    ot("JDB", "JudgB", "Judges B"),
    ot("TBS", "TobS", "Tobit S"),
    ot("SST", "SusTh", "Susanna (Theodotion)"),
    ot("DNT", "DanTh", "Daniel (Theodotion)"),
    ot("BLT", "BelTh", "Bel (Theodotion)"),
    ot("EZA", "4Ezra", "Apocalypse of Ezra"),
    ot("5EZ", "5Ezra", "5 Ezra"),
    ot("6EZ", "6Ezra", "6 Ezra"),
    ot("DAG", "DanGr", "Daniel (Greek)"),
    ot("PS3", "5ApocSyrPss", "Psalms 152-155"),
    ot("2BA", "2Bar", "II Baruch"),
    ot("LBA", "EpBar", "Letter of Baruch"),
    ot("JUB", "Jub", "Jubilees"),
    ot("ENO", "1En", "I Enoch"),
    ot("1MQ", "1Meq", "I Meqabyan"),
    ot("2MQ", "2Meq", "II Meqabyan"),
    ot("3MQ", "3Meq", "III Meqabyan"),
    ot("REP", "Reproof", "Reproof"),
    ot("4BA", "4Bar", "IV Baruch"),
    nt("LAO", "EpLao", "Laodiceans"),
];
