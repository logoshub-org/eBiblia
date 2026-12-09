// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

package org.logoshub.ebiblia

import org.json.JSONObject

// Texts parsed and presented for the reader: [EbLibrary.text] and its kin give encoded text, bytes
// ScriptureViewer's `ScriptureText(encoded)` reads; eBiblia and ScriptureViewer do not depend on each other. Also a USFM Bible's
// books, versification and features, and Paratext's versifications.

/** The reader's options for a text (ScriptureViewer's `ScriptureDisplayOptions`), as a set of [Eb]'s `OPTION_` bits. A module's
 *  accents and points are taken out only when its conf declares the filter and the option to keep them is off; a USFM Bible's
 *  as chosen. */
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

/** A verse numbered by a Paratext versification: "ESG 4:17a" is book "EsthGr", chapter 4, verse 17, part "a". */
data class EbParatextVerse(val book: String, val chapter: Int, val verse: Int, val part: String?) {
    internal companion object {
        fun of(o: JSONObject) = EbParatextVerse(o.getString("book"), o.getInt("chapter"), o.getInt("verse"), o.text("part"))
    }
}

/** A versification as Paratext writes one (SIL's six, or a USFM Bible's own): its books, and where its verses are in the
 *  Original. */
data class EbParatextVersification(
    /** "English", "Original", or a `.vrs` file's own name. */
    val name: String,
    val books: List<Book>,
    val mappings: List<Mapping>,
    val excluded: List<EbParatextVerse>,
    /** For a USFM Bible's: where it came from, "chosen" (its record names it), "settings" or "vrsFile" (its folder declares
     *  it), "bestFit" (its text fits it best); null for one of the six. */
    val source: String?,
    /** The `.vrs` file's name, for "vrsFile". */
    val file: String?,
) {
    data class Book(
        val osis: String,
        /** SWORD's English name ("I Samuel"), or Paratext's for a book SWORD lacks. */
        val name: String,
        val newTestament: Boolean,
        /** The verses in each chapter, first chapter first. */
        val versesPerChapter: List<Int>,
    )

    data class Mapping(val here: EbParatextVerse, val original: EbParatextVerse, val count: Int)

    internal companion object {
        fun of(o: JSONObject) = EbParatextVersification(
            name = o.getString("name"),
            books = o.optJSONArray("books").objects().map { b ->
                val chapters = b.optJSONArray("versesPerChapter")
                Book(b.getString("osis"), b.text("name") ?: b.getString("osis"), b.optBoolean("newTestament"),
                    if (chapters == null) emptyList() else (0 until chapters.length()).map { chapters.getInt(it) })
            },
            mappings = o.optJSONArray("mappings").objects().map { m ->
                Mapping(EbParatextVerse.of(m.getJSONObject("here")), EbParatextVerse.of(m.getJSONObject("original")), m.getInt("count"))
            },
            excluded = o.optJSONArray("excluded").objects().map(EbParatextVerse::of),
            source = o.text("source"),
            file = o.text("file"),
        )
    }
}

/** A USFM Bible as eBiblia reads it: its book files, its versification, and what its text carries. */
data class EbUsfmBibleInfo(
    /** Its folder's name. */
    val name: String,
    /** Its books as its files hold them, with a Paratext system's name and mappings. */
    val versification: EbParatextVersification,
    /** Its book files, in Paratext's order. */
    val books: List<BookFile>,
    val features: Features,
) {
    data class BookFile(
        /** The USFM code ("GEN"). */
        val code: String,
        val osis: String,
        /** SWORD's English name. */
        val name: String,
        /** The book's own titles: `\toc2` (else `\h`), `\toc1`, `\toc3`. */
        val shortName: String?,
        val longName: String?,
        val abbreviation: String?,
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
                versification = EbParatextVersification.of(o.getJSONObject("versification")),
                books = o.optJSONArray("books").objects().map { b ->
                    val chapters = b.optJSONArray("chapters")
                    BookFile(b.getString("code"), b.getString("osis"), b.text("name") ?: b.getString("osis"), b.text("shortName"),
                        b.text("longName"), b.text("abbreviation"),
                        if (chapters == null) emptyList() else (0 until chapters.length()).map { chapters.getInt(it) })
                },
                features = Features(f.optBoolean("headings"), f.optBoolean("footnotes"), f.optBoolean("crossReferences"),
                    f.optBoolean("redLetter"), f.optBoolean("strongs"), f.optBoolean("morphology")),
            )
        }
    }
}
