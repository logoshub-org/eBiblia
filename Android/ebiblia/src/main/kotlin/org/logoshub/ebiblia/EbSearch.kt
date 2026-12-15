// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

// What a search asks for and what it finds ([EbLibrary.search]).

/**
 * A search: what the reader typed, and how they chose to have it taken. What is typed may say more than the choices do: `"a
 * phrase"`, `bless*` for a word's beginning, `AND` or `&&`, `OR` or `||`, parentheses, `lemma:G26` for a Strong's number.
 */
data class EbSearch(
    val text: String,
    val words: Words = Words.ALL,
    /** Each word is a word's beginning ("bless" finds "blessed"); not a phrase's. */
    val wordStarts: Boolean = false,
    /** A word that is a Strong's number ("G26", "H0430" or "H430", "430" in either language) is that number; other words are
     *  words. Numbers are not a phrase: [Words.PHRASE] is then [Words.ALL]. */
    val strongs: Boolean = false,
) {
    /** How the words typed side by side are taken. */
    enum class Words {
        /** A verse has all of them. */
        ALL,

        /** A verse has any of them. */
        ANY,

        /** All that is typed is one phrase. */
        PHRASE,
    }

    /** The choices as [EbNative] takes them ([Eb]'s SEARCH_ constants). */
    internal val how: Int
        get() = when (words) {
            Words.ALL -> 0
            Words.ANY -> Eb.SEARCH_ANY_WORD
            Words.PHRASE -> Eb.SEARCH_PHRASE
        } + (if (wordStarts) Eb.SEARCH_WORD_STARTS else 0) + (if (strongs) Eb.SEARCH_STRONGS else 0)
}

/** Where a search looks. */
sealed interface EbSearchRange {
    data object All : EbSearchRange
    data object OldTestament : EbSearchRange
    data object NewTestament : EbSearchRange

    /** The book of a reference ("John 3" searches John), in [EbVersification.locale] or in English. */
    data class Book(val reference: String) : EbSearchRange
}

/** A verse a search found. */
data class EbSearchHit(
    /** The book's OSIS id ("John"). */
    val book: String,
    val chapter: Int,
    /** For a title, the verse it stands before. */
    val verse: Int,
    /** The last verse of a bridge, or null. */
    val lastVerse: Int?,
    /** Found in a psalm's canonical title, not in the verse. */
    val title: Boolean,
    /** The reference in [EbVersification.locale] ("John 3:16", "3 John 1:2"); a bridge's whole ("John 3:16-17"). */
    val text: String,
    /** The reference in English. */
    val englishText: String,
)

/** A range of a text (`ScriptureText.text`), in UTF-16. */
data class EbTextRange(val start: Int, val length: Int)

/** "Did you mean …?": a word of a search the index lacks, and its closest words. */
data class EbSuggestion(val word: String, val candidates: List<String>)
