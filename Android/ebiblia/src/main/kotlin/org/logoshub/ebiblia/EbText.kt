// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

import org.json.JSONObject

// Texts parsed and presented for the reader: [EbLibrary.text] and its kin give an [EbScriptureText]. Also a USFM Bible's books,
// versification and features.

/** The reader's options for a text, as a set of [Eb]'s `OPTION_` bits. A module's accents and points are taken out only when
 *  its conf declares the filter and the option to keep them is off; a USFM Bible's as chosen. */
data class EbTextOptions(val bits: Int = 0) {
    operator fun plus(other: EbTextOptions) = EbTextOptions(bits or other.bits)
    operator fun contains(other: EbTextOptions) = bits and other.bits == other.bits

    companion object {
        val NONE = EbTextOptions()
        val HEADINGS = EbTextOptions(Eb.OPTION_HEADINGS)
        val FOOTNOTES = EbTextOptions(Eb.OPTION_FOOTNOTES)
        val CROSS_REFERENCES = EbTextOptions(Eb.OPTION_CROSS_REFERENCES)
        val STRONGS = EbTextOptions(Eb.OPTION_STRONGS)
        val MORPHOLOGY = EbTextOptions(Eb.OPTION_MORPHOLOGY)
        val RED_LETTER = EbTextOptions(Eb.OPTION_RED_LETTER)
        val VERSE_PER_LINE = EbTextOptions(Eb.OPTION_VERSE_PER_LINE)
        /** Keep Greek accents. */
        val GREEK_ACCENTS = EbTextOptions(Eb.OPTION_GREEK_ACCENTS)
        /** Keep Hebrew vowel points. */
        val HEBREW_POINTS = EbTextOptions(Eb.OPTION_HEBREW_POINTS)
        /** Keep Hebrew cantillation. */
        val CANTILLATION = EbTextOptions(Eb.OPTION_CANTILLATION)
    }
}

/** A USFM Bible as eBiblia reads it: its book files, its versification, and what its text carries. */
data class EbUsfmBibleInfo(
    /** Its folder's name. */
    val name: String,
    /** The versification it follows ("NRSV", one of [EbVersification.systems]), as an [EbModuleInfo] names a module's: the one
     *  its record chooses, else the nearest to its books. Its books, chapters and verses are its own, below. */
    val versification: String,
    /** Its books as its files hold them, in their order. */
    val books: List<BookFile>,
    val features: Features,
) {
    data class BookFile(
        /** The USFM code ("GEN"). */
        val code: String,
        val osis: String,
        /** In English: SWORD's name, or USFM's for a book SWORD does not have. */
        val name: String,
        /** The book's own titles: `\toc2` (else `\h`), `\toc1`, `\toc3`. */
        val shortName: String?,
        val longName: String?,
        val abbreviation: String?,
        val newTestament: Boolean,
        /** Each chapter's last verse, the first chapter first; 0 for a chapter the book does not have. */
        val versesPerChapter: List<Int>,
        /** The chapters in the file's order. */
        val chapters: List<Int>,
    )

    data class Features(
        val headings: Boolean,
        val footnotes: Boolean,
        val crossReferences: Boolean,
        val redLetter: Boolean,
        val strongs: Boolean,
        val morphology: Boolean,
    )

    internal companion object {
        fun of(o: JSONObject): EbUsfmBibleInfo {
            val f = o.optJSONObject("features") ?: JSONObject()
            return EbUsfmBibleInfo(
                name = o.getString("name"),
                versification = o.getString("versification"),
                books = o.optJSONArray("books").objects().map { b ->
                    val numbers = { key: String -> b.optJSONArray(key).let { a -> (0 until (a?.length() ?: 0)).map { a!!.getInt(it) } } }
                    BookFile(b.getString("code"), b.getString("osis"), b.text("name") ?: b.getString("osis"), b.text("shortName"),
                        b.text("longName"), b.text("abbreviation"), b.optBoolean("newTestament"), numbers("versesPerChapter"),
                        numbers("chapters"))
                },
                features = Features(f.optBoolean("headings"), f.optBoolean("footnotes"), f.optBoolean("crossReferences"),
                    f.optBoolean("redLetter"), f.optBoolean("strongs"), f.optBoolean("morphology")),
            )
        }
    }
}
