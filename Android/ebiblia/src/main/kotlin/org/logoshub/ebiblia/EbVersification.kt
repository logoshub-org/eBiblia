// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

import java.util.concurrent.ConcurrentHashMap
import org.json.JSONArray
import org.json.JSONObject

/** One book of a versification system. */
data class EbVersificationBook(
    /** In the locale ("3 John", "Genèse"). */
    val name: String,
    /** "Gen". */
    val osis: String,
    val newTestament: Boolean,
    /** The verses in each chapter, first chapter first. */
    val versesPerChapter: List<Int>,
    val abbreviation: String = osis,
    /** In English ("Genesis"), whatever the locale. */
    val englishName: String = name,
) {
    val chapters: Int get() = versesPerChapter.size
}

/** A verse a reference names. */
data class EbVerse(
    /** The OSIS id ("John"). */
    val book: String,
    val chapter: Int,
    val verse: Int,
    /** "John.3.16". */
    val osis: String,
    /** The reference in the locale ("3 John 1:2"). */
    val text: String,
    /** In English, whatever the locale. */
    val englishText: String,
) {
    internal companion object {
        fun from(verse: JSONObject) = EbVerse(verse.getString("book"), verse.getInt("chapter"), verse.getInt("verse"),
            verse.getString("osis"), verse.getString("text"), verse.getString("englishText"))
    }
}

/** What a reference names ([EbVersification.reference]). */
data class EbReference(
    /** The book's OSIS id ("3John"). */
    val book: String,
    /** The book in the locale ("3 John"). */
    val name: String,
    /** In English, whatever the locale. */
    val englishName: String,
    /** Null for a book alone ("Jude"). */
    val chapter: Int?,
    val verse: Int?,
    /** The last of several verses ("John 3:16-18"). */
    val lastVerse: Int?,
)

/** A chapter of a work: one stepped to ([EbLibrary.step]), or one a reference or a reading plan names. */
data class EbWorkChapter(
    /** The OSIS id ("3John"). */
    val book: String,
    val chapter: Int,
    /** Its last verse: where stepping back into it starts. */
    val lastVerse: Int,
    /** Its reference in the locale ("3 John 1"). */
    val text: String,
    /** In English, whatever the locale. */
    val englishText: String,
) {
    internal companion object {
        fun of(o: JSONObject) = EbWorkChapter(o.getString("book"), o.getInt("chapter"), o.getInt("lastVerse"), o.getString("text"),
            o.getString("englishText"))
    }
}

/** A locale eBiblia has book names for ([name] "de", "pt_BR"). */
data class EbLocale(val name: String, val description: String)

/**
 * Versification systems, book names and references: not tied to a library. They are read and written in [locale], the
 * interface language chosen once for the app with [chooseLocale]. A book has one name in a language, the one shown ("3 John"
 * for SWORD's "III John"); SWORD's spelling is understood wherever a name is given. The same calls as Swift's `EbVersification`.
 */
object EbVersification {
    /** The locale book names and references are read and written in (null: English). Reading a chapter by its reference, a
     *  search's keys and the books' names follow it. */
    @Volatile
    var locale: String? = null

    private val booksBySystem = ConcurrentHashMap<String, List<EbVersificationBook>>()

    /** Chooses the locale for the reader's preferred languages ("fr-CA", "en"), the first preferred first: the first eBiblia has,
     *  by its whole name or a shorter form; English when none. Its name. */
    fun chooseLocale(preferredLanguages: List<String>): String {
        val chosen = EbNative.localeChoose(JSONArray(preferredLanguages).toString()).json() as? JSONObject
        val name = chosen?.text("name") ?: "en"
        locale = if (name == "en") null else name
        return name
    }

    /** The locales eBiblia has book names for, English first. */
    val locales: List<EbLocale>
        get() = (EbNative.locales().json() as? JSONArray).objects().map { EbLocale(it.getString("name"), it.text("description") ?: it.getString("name")) }

    /** The versification systems ("KJV", "NRSV", ...). */
    val systems: List<String> get() = (EbNative.versificationSystems().json() as? JSONArray).strings()

    /** The books of a system in canonical order, named in [locale]; an unknown system gives KJV's. */
    fun books(system: String): List<EbVersificationBook> {
        val locale = locale
        val key = system + "\u0000" + (locale ?: "")
        booksBySystem[key]?.let { return it }
        val found = EbNative.versificationBooks(system.ifEmpty { null }, locale).json() as? JSONObject
        val books = found?.optJSONArray("books").objects().map { b ->
            val chapters = b.optJSONArray("versesPerChapter")
            EbVersificationBook(
                name = b.getString("name"),
                osis = b.getString("osis"),
                newTestament = b.optBoolean("newTestament"),
                versesPerChapter = if (chapters == null) emptyList() else (0 until chapters.length()).map { chapters.getInt(it) },
                abbreviation = b.text("abbreviation") ?: b.getString("osis"),
                englishName = b.text("englishName") ?: b.getString("name"),
            )
        }
        if (books.isNotEmpty()) booksBySystem[key] = books
        return books
    }

    /** The verses a reference names ("Jn 3:16", "1 Cor 13", "Rom 5, 8:1-4", "Gen.1.1"), read in a system (null: KJV) with the
     *  book names of [locale] and English ones. */
    fun verses(reference: String, versification: String? = null): List<EbVerse> {
        val found = try {
            EbNative.verses(reference, versification, locale).json() as? JSONArray
        } catch (e: EbException) {
            null
        }
        return found.objects().map { EbVerse.from(it) }
    }

    /** What a reference names, its book written out in full ("3 John 1:2", "John 3:16-18", "Jude"): in [locale], in English or
     *  another of SWORD's languages, or as its OSIS id. Null when there is no such book, or what follows it is not a chapter and
     *  verses. [verses] reads what a reader types. */
    fun reference(text: String): EbReference? {
        val found = EbNative.reference(text, locale).json() as? JSONObject ?: return null
        fun number(key: String) = if (found.isNull(key)) null else found.getInt(key)
        return EbReference(found.getString("book"), found.getString("name"), found.getString("englishName"), number("chapter"),
            number("verse"), number("lastVerse"))
    }

    /** A reference as a tab's title shows it: the book cut to three letters (as a reader sees letters: one with its marks is one),
     *  keeping a number before it ("1 Corinthians 3:16" is "1 Cor 3:16", "1. Mose 3:1" is "1. Mos 3:1"); a book of three letters or
     *  fewer whole; text with no space (the app's name) as it is. */
    fun titleReference(text: String): String = EbNative.referenceTitle(text).json() as? String ?: text

    /** The line put above copied verses: "John 3:16 KJV", "John 3:16–18 KJV" (an en dash), or the reference alone with no
     *  [module]. [chapter] is the chapter's reference as shown ("3 John 1"). */
    fun copyReferenceLine(chapter: String, firstVerse: Int, lastVerse: Int, module: String?): String =
        EbNative.referenceCopyLine(chapter, firstVerse, lastVerse, module).json() as? String ?: "$chapter:$firstVerse"
}
