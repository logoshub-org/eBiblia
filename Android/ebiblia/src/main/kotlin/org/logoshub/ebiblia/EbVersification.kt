// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

package org.logoshub.ebiblia

import java.util.concurrent.ConcurrentHashMap
import org.json.JSONArray
import org.json.JSONObject

/** One book of a versification system. */
data class EbVersificationBook(
    /** As the locale names it ("III John", "Genèse"). */
    val name: String,
    /** "Gen". */
    val osis: String,
    val newTestament: Boolean,
    /** The verses in each chapter, first chapter first. */
    val versesPerChapter: List<Int>,
    /** The name as the app shows it: Roman numerals as digits, and no "of John" ("III John" is "3 John"). */
    val displayName: String = name,
    val abbreviation: String = osis,
    /** SWORD's English name ("Genesis"). */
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
    /** In the locale, as SWORD writes it ("III John 1:2"). */
    val text: String,
    /** As the apps show it ("3 John 1:2"). */
    val displayText: String,
)

/** A locale eBiblia has book names for ([name] "de", "pt_BR"). */
data class EbLocale(val name: String, val description: String)

/**
 * Versification systems, book names and references: not tied to a library. They are read and written in [locale], the
 * interface language chosen once for the app with [chooseLocale]. The same calls as Swift's `EbVersification`.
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

    /** One of Paratext's six versifications (for USFM Bibles), by its code ("eng") or name ("English"), in any case; null for
     *  any other name. */
    fun paratextSystem(name: String): EbParatextVersification? =
        try {
            (EbNative.versificationParatext(name).json() as? JSONObject)?.let(EbParatextVersification::of)
        } catch (e: EbException) {
            null
        }

    /** Paratext's six versifications, in Paratext's numbering (Original, Septuagint, Vulgate, English, Russian Protestant,
     *  Russian Orthodox). */
    val paratextSystems: List<EbParatextVersification> by lazy {
        (EbNative.versificationParatext(null).json() as? JSONArray).objects().map(EbParatextVersification::of)
    }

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
                displayName = b.text("displayName") ?: b.getString("name"),
                abbreviation = b.text("abbreviation") ?: b.getString("osis"),
                englishName = b.text("englishName") ?: b.getString("name"),
            )
        }
        if (books.isNotEmpty()) booksBySystem[key] = books
        return books
    }

    /** SWORD's English name for a book named in [locale] ("1. Mose" is "Genesis"); the name itself when it is not known. */
    fun englishBookName(name: String): String = EbNative.englishBookName(name, locale).json() as? String ?: name

    /** The verses a reference names ("Jn 3:16", "1 Cor 13", "Rom 5, 8:1-4", "Gen.1.1"), read in a system (empty: KJV) with the
     *  book names of [locale] and English ones. */
    fun verses(reference: String, versification: String = ""): List<EbVerse> {
        val found = try {
            EbNative.verses(reference, versification.ifEmpty { null }, locale).json() as? JSONArray
        } catch (e: EbException) {
            null
        }
        return found.objects().map {
            val text = it.text("text") ?: ""
            EbVerse(it.getString("book"), it.getInt("chapter"), it.getInt("verse"), it.text("osis") ?: "", text,
                it.text("displayText") ?: text)
        }
    }

    /** The verses a passage names ("John 3:16-18, Rom 5"), one reference each as the apps write them ("John 3:16"). */
    fun verseReferences(passage: String, versification: String = ""): List<String> = verses(passage, versification).map { it.displayText }

    /** A reference with SWORD's Roman numerals as digits ("III John 1:1" is "3 John 1:1"). */
    fun referenceString(reference: String): String =
        reference.replace("III ", "3 ").replace("II ", "2 ").replace("I ", "1 ").replace(" of John ", " ")
}
