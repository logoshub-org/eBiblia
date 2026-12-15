// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! References as the readers show them: the short form in a tab's title, and the line put above copied text. They are
//! written from what a reference already says ("1 Corinthians 3:16"); what it names is `reference`'s to read.
//!
//! A character here is what a reader sees as one (a grapheme cluster: a letter with its marks), so a book name in any
//! script is cut between letters, never inside one.

use unicode_segmentation::UnicodeSegmentation;

/// A reference as a tab's title shows it: the book cut to three letters, keeping a number before it ("1 Corinthians 3:16"
/// is "1 Cor 3:16", "Genesis 1:1" is "Gen 1:1", "1. Mose 3:1" is "1. Mos 3:1", "Song of Solomon 2:3" is "Son 2:3"). The
/// book is cut before the space ahead of the chapter, so a book of fewer letters is kept whole ("詩篇 23" stays so). Text
/// with no space (the app's name) is returned as it is.
pub fn title_reference(title: &str) -> String {
    let letters: Vec<&str> = title.graphemes(true).collect();
    let Some(last_space) = letters.iter().rposition(|&l| l == " ") else {
        return title.to_string();
    };
    let first_space = letters[..last_space].iter().position(|&l| l == " ");
    // one or two characters before the name are its number: "1 Cor", "1. Mos"
    let start = match first_space {
        Some(at @ (1 | 2)) => at + 1,
        _ => 0,
    };
    let end = (start + 3).min(last_space);
    [&letters[..start], &letters[start..end], &letters[last_space..]]
        .iter()
        .flat_map(|part| part.iter())
        .copied()
        .collect()
}

/// The line put above copied text: "John 3:16 KJV", "John 3:16–18 KJV" (an en dash between the verses), or the
/// reference alone when no module is named. `chapter` is the chapter's reference as shown ("3 John 1").
pub fn copy_reference_line(chapter: &str, first_verse: i32, last_verse: i32, module: Option<&str>) -> String {
    let verses =
        if first_verse == last_verse { first_verse.to_string() } else { format!("{first_verse}\u{2013}{last_verse}") };
    match module {
        Some(module) => format!("{chapter}:{verses} {module}"),
        None => format!("{chapter}:{verses}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tabs_title_cuts_the_book_to_three_letters_keeping_a_number_before_it() {
        // the apps' cases (EBReaderTests)
        assert_eq!(title_reference("Genesis 1:1"), "Gen 1:1");
        assert_eq!(title_reference("1 Corinthians 3:16"), "1 Cor 3:16");
        assert_eq!(title_reference("1. Mose 3:1"), "1. Mos 3:1");
        assert_eq!(title_reference("Song of Solomon 2:3"), "Son 2:3");
        assert_eq!(title_reference("Job 1:1"), "Job 1:1");
        assert_eq!(title_reference("PocketSword"), "PocketSword");
        // a short name is kept whole, not run into the chapter (the apps gave "詩篇  23")
        assert_eq!(title_reference("詩篇 23"), "詩篇 23");
        assert_eq!(title_reference("Ri 3:1"), "Ri 3:1");
        // a letter with its marks is one letter
        assert_eq!(title_reference("בְּרֵאשִׁית 1:1"), "בְּרֵא 1:1");
        assert_eq!(title_reference(""), "");
    }

    #[test]
    fn the_line_above_copied_text_names_the_verses_and_the_module() {
        assert_eq!(copy_reference_line("John 3", 16, 16, Some("KJV")), "John 3:16 KJV");
        assert_eq!(copy_reference_line("3 John 1", 2, 4, Some("KJV")), "3 John 1:2\u{2013}4 KJV");
        assert_eq!(copy_reference_line("John 3", 1, 1, None), "John 3:1");
    }
}
