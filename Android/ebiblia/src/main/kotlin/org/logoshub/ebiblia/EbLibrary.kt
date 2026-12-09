// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

package org.logoshub.ebiblia

import java.util.concurrent.locks.ReentrantReadWriteLock
import kotlin.concurrent.read
import kotlin.concurrent.write
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

// The apps' API over EbNative: the installed modules and Bibles, reading, looking up and searching them. The API and how it
// behaves: docs/API.md.

/** A module's facts, as the lists, the readers and the About page need them. */
data class EbModuleInfo(
    val name: String,
    /** The description, or the name when it has none: the text a row shows. */
    val title: String,
    val description: String,
    /** SWORD's type string ("Biblical Texts", "Commentaries", "Lexicons / Dictionaries", "Generic Books"). */
    val type: String,
    /** The list the apps show it in; null for one shown in none (a glossary, an essay, a general book). */
    val kind: EbModuleKind?,
    val category: String?,
    val language: String?,
    val version: String?,
    val sourceType: String?,
    /** "KJV" when the conf names none. */
    val versification: String,
    val rightToLeft: Boolean,
    val unicode: Boolean,
    val osisQToTick: Boolean,
    /** A Bible or commentary: its entries are keyed by verse. */
    val verseKeyed: Boolean,
    /** Enciphered (its conf has a CipherKey entry). */
    val encrypted: Boolean,
    /** Enciphered and no key entered: it cannot be read until one is. */
    val locked: Boolean,
    val declaresGreekAccents: Boolean,
    val declaresHebrewPoints: Boolean,
    val declaresCantillation: Boolean,
    /** A module the apps do not list (a utility one). */
    val utility: Boolean,
    /** Why eBiblia does not read it, or null. */
    val refused: String?,
) {
    internal companion object {
        fun of(o: JSONObject) = EbModuleInfo(
            name = o.getString("name"),
            title = o.text("title") ?: o.getString("name"),
            description = o.text("description") ?: "",
            type = o.text("type") ?: "",
            kind = o.text("kind")?.let { k -> EbModuleKind.entries.firstOrNull { it.json == k } },
            category = o.text("category"),
            language = o.text("language"),
            version = o.text("version"),
            sourceType = o.text("sourceType"),
            versification = o.text("versification") ?: "KJV",
            rightToLeft = o.optBoolean("rightToLeft"),
            unicode = o.optBoolean("unicode"),
            osisQToTick = o.optBoolean("osisQToTick", true),
            verseKeyed = o.optBoolean("verseKeyed"),
            encrypted = o.optBoolean("encrypted"),
            locked = o.optBoolean("locked"),
            declaresGreekAccents = o.optBoolean("declaresGreekAccents"),
            declaresHebrewPoints = o.optBoolean("declaresHebrewPoints"),
            declaresCantillation = o.optBoolean("declaresCantillation"),
            utility = o.optBoolean("utility"),
            refused = o.text("refused"),
        )
    }
}

/** The kinds of module the reader's lists show. */
enum class EbModuleKind(internal val json: String, /** SWORD's type string for the kind. */ val type: String) {
    BIBLE("bible", "Biblical Texts"),
    COMMENTARY("commentary", "Commentaries"),
    DICTIONARY("dictionary", "Lexicons / Dictionaries"),
    /** A dictionary with a Category of its own. */
    DEVOTIONAL("devotional", "Lexicons / Dictionaries"),
}

/** One chapter of a verse-keyed module ([osisBook] "Ps"). Verse 0 is the chapter's introduction (often empty). */
data class EbChapter(val osisBook: String, val chapter: Int, val verses: List<Pair<Int, String>>)

/** A verse of a chapter as plain text, the words alone, as the search reads it. */
data class EbVerseText(
    /** For a title, the verse it stands before (0 when none follows). */
    val verse: Int,
    /** The last verse of a bridge, or null. */
    val lastVerse: Int?,
    /** A psalm's canonical title. */
    val title: Boolean,
    val text: String,
)

/** A field of a module's About page, as the library works it out. */
data class EbAboutField(
    /** A localisation key ("AboutModuleName"). */
    val title: String,
    val kind: Kind,
    val text: String,
    /** For [Kind.FEATURES]: localisation keys, one line each. */
    val features: List<String>,
    /** The text starts a line of its own. */
    val block: Boolean,
) {
    enum class Kind {
        /** [text] as it is. */
        PLAIN,
        /** [text] was RTF in the conf, made plain text. */
        RTF,
        /** [text] is a language code, for the app to name. */
        LANGUAGE,
        FEATURES,
    }

    internal companion object {
        fun list(json: Any?): List<EbAboutField> = (json as? JSONArray).objects().mapNotNull { o ->
            val kind = when (o.text("kind")) {
                "plain" -> Kind.PLAIN
                "rtf" -> Kind.RTF
                "language" -> Kind.LANGUAGE
                "features" -> Kind.FEATURES
                else -> return@mapNotNull null
            }
            EbAboutField(o.text("title") ?: "", kind, o.text("text") ?: "", o.optJSONArray("features").strings(), o.optBoolean("block"))
        }
    }
}

/** An installed USFM Bible: [name] is its folder's, the name it is read, searched and removed by. */
data class EbUsfmBible(
    val name: String,
    val title: String,
    val shortName: String?,
    val folder: String,
    /** Its catalogue record (JSON, the apps' EBUSFMTranslation keys). */
    val record: String,
) {
    internal companion object {
        fun of(o: JSONObject) = EbUsfmBible(
            o.getString("name"), o.text("title") ?: o.getString("name"), o.text("shortName"), o.text("folder") ?: "",
            o.opt("record")?.toString() ?: "null")
    }
}

enum class EbSearchRange { ALL, OLD_TESTAMENT, NEW_TESTAMENT, BOOK }

/** A verse a search found. */
data class EbSearchHit(
    /** The book's OSIS id ("John"). */
    val book: String,
    val chapter: Int,
    /** For a title, the verse it stands before. */
    val verse: Int,
    /** The last verse of a bridge, or null. */
    val lastVerse: Int?,
    /** A psalm's canonical title. */
    val title: Boolean,
    /** The verse as SWORD's search wrote it, in [EbVersification.locale] ("John 3:16", "3 John 1:2"). */
    val key: String,
)

class EbSearchResult(val hits: List<EbSearchHit>) {
    /** The hits as SWORD's search wrote them. */
    val keys: List<String> get() = hits.map { it.key }
}

/** "Did you mean …?": a word of the query the index lacks, and its closest words. */
data class EbSuggestion(val word: String, val candidates: List<String>)

/**
 * The installed SWORD modules (in [path]: mods.d and modules) and USFM Bibles (in [usfmFolder]), read through eBiblia, with
 * the search indexes beside each module or Bible (`ebiblia-index` in its folder), or in [indexFolder] when one is given. Its calls may be made from any thread at once; long ones (installing, building an index)
 * are to be made off the main thread, and do not hold reading up. It sees modules installed or removed by anyone: it reads its
 * folders again by itself when a conf has changed. Close it when done.
 */
class EbLibrary(val path: String, val usfmFolder: String? = null, val indexFolder: String? = null) : AutoCloseable {
    private var handle: Long = EbNative.libraryOpen(path, usfmFolder, indexFolder)
    private val open = ReentrantReadWriteLock()

    init {
        require(handle != 0L) { "eBiblia could not open $path" }
    }

    /** Closes the library once the calls running on it are done; it must not be used again. */
    override fun close() = open.write {
        if (handle != 0L) {
            EbNative.libraryClose(handle)
            handle = 0
        }
    }

    /** Runs [body] with the open handle, while it stays open. */
    internal fun <T> withHandle(body: (Long) -> T): T = open.read {
        check(handle != 0L) { "the library is closed" }
        body(handle)
    }

    /** The result of a call, or null when it fails. */
    private fun <T> call(body: (Long) -> T): T? = withHandle { handle ->
        try {
            body(handle)
        } catch (e: EbException) {
            null
        }
    }

    /** Reads the folders again: modules were installed or removed. */
    fun reload() {
        call { EbNative.libraryReload(it) }
    }

    // ---- The modules

    /** The listed modules' facts, by name (utility modules left out). */
    fun modules(): List<EbModuleInfo> =
        (call { EbNative.libraryModules(it).json() } as? JSONArray).objects().map(EbModuleInfo::of)

    fun moduleNames(): List<String> = modules().map { it.name }

    /** A module's facts, listed or not; null when there is none of that name. */
    fun info(name: String): EbModuleInfo? = (call { EbNative.libraryModule(it, name).json() } as? JSONObject)?.let(EbModuleInfo::of)

    /** A value from the module's conf ("About", "DistributionLicense", "InstallSize", ...), null when the conf has none. */
    fun configEntry(name: String, key: String): String? = call { EbNative.libraryConfigEntry(it, name, key).json() } as? String

    /** Whether the module declares a feature ("GreekDef", "StrongsNumbers", ...). */
    fun hasFeature(name: String, feature: String): Boolean = call { EbNative.libraryHasFeature(it, name, feature).json() } == true

    /** The modules of a kind, by name: the apps' lists. */
    fun modules(kind: EbModuleKind): List<EbModuleInfo> = modules().filter { it.kind == kind }

    /** The installed USFM Bibles, by title. */
    fun usfmBibles(): List<EbUsfmBible> = (call { EbNative.libraryUsfmBibles(it).json() } as? JSONArray).objects().map(EbUsfmBible::of)

    // ---- Installing and removing

    /** Installs every module of an unpacked folder of modules (mods.d and modules), each replacing one of its name; the names
     *  installed (one eBiblia does not read is refused, and not named). */
    fun installFromFolder(folder: String): List<String> = installed(call { EbNative.libraryInstallFolder(it, folder).json() })

    /** Installs the modules of a zip laid out as a library, as [installFromFolder]. */
    fun installFromZip(zip: String): List<String> = installed(call { EbNative.libraryInstallZip(it, zip).json() })

    private fun installed(json: Any?): List<String> =
        (json as? JSONArray).objects().filter { it.optBoolean("installed") }.map { it.getString("name") }

    /** Removes a module (or, with no SWORD module of that name, the USFM Bible) and its search index. */
    fun remove(name: String): Boolean = call { EbNative.libraryRemove(it, name) } != null

    // ---- Locked modules

    /**
     * Keeps the key the reader entered in the module's conf; null takes it out, leaving the module locked.
     * False for a module that is not enciphered, or a key a conf cannot hold.
     */
    fun setCipherKey(name: String, key: String?): Boolean = call { EbNative.librarySetCipherKey(it, name, key) } != null

    /** Gives the keys an app kept itself (in its preferences) to the modules still locked, so they are kept in
     *  their confs from now on. The names given a key. */
    fun adoptCipherKeys(keys: Map<String, String>): List<String> =
        keys.toSortedMap().filter { (name, key) -> info(name)?.locked == true && setCipherKey(name, key) }.keys.toList()

    // ---- Reading

    /**
     * A whole chapter: [reference] ("Genesis 1", "1. Mose 1") read in the module's versification with the book names of
     * [EbVersification.locale] and English ones. Raw is the module's own markup; [plain] the words alone (eBiblia's own plain
     * text, as the search reads it: a psalm's title starts the verse it stands before, a bridge is given at its first verse).
     * Null when the module is not there or not verse-keyed, is locked, or has no such chapter.
     */
    fun readChapter(name: String, reference: String, plain: Boolean = false): EbChapter? {
        val place = place(name, reference) ?: return null
        if (!plain) return chapter(name, place.book, place.chapter)
        val verses = verseTexts(name, place.book, place.chapter) ?: return null
        val entries = ArrayList<Pair<Int, String>>()
        var title: String? = null
        for (verse in verses) {
            if (verse.title) {
                title = verse.text
                continue
            }
            entries += verse.verse to (title?.let { it + "\n" + verse.text } ?: verse.text)
            title = null
        }
        return EbChapter(place.book, place.chapter, entries)
    }

    /** A whole chapter in the module's own markup, by its book's OSIS id ("Ps") and number; an entry linked to the one before
     *  has its text. */
    fun chapter(name: String, book: String, chapter: Int): EbChapter? {
        val table = call { EbTable(EbNative.libraryChapter(it, name, book, chapter)) } ?: return null
        return EbChapter(book, chapter, (0 until table.rows).map { table.cell(it, Eb.CHAPTER_VERSE) to table.string(it, Eb.CHAPTER_TEXT) })
    }

    /** A chapter's verses as plain text, the words alone (a psalm's title its own row), from a Bible or commentary, SWORD's or
     *  USFM. */
    fun verseTexts(name: String, book: String, chapter: Int): List<EbVerseText>? {
        val table = call { EbTable(EbNative.libraryVerseTexts(it, name, book, chapter)) } ?: return null
        return (0 until table.rows).map {
            val last = table.cell(it, Eb.VERSE_LAST_VERSE)
            EbVerseText(table.cell(it, Eb.VERSE_VERSE), last.takeIf { l -> l != 0 }, table.cell(it, Eb.VERSE_TITLE) != 0,
                table.string(it, Eb.VERSE_TEXT))
        }
    }

    /** The plain text of one verse ("John 3:16", "Gen.1.1", or as the locale writes it), the words alone; null when the module
     *  has none. A verse inside a bridge has the bridge's text. */
    fun readStripped(name: String, key: String): String? {
        val place = place(name, key) ?: return null
        val verses = verseTexts(name, place.book, place.chapter) ?: return null
        return verses.firstOrNull { !it.title && place.verse in it.verse..(it.lastVerse ?: it.verse) }?.text
    }

    /** An entry of a dictionary-like module, found as SWORD finds it (case aside; Strong's numbers with or without their
     *  zeros): the key as the module names it, and the entry in its markup. */
    fun readEntry(name: String, key: String): Pair<String, String>? {
        val entry = call { EbNative.libraryEntry(it, name, key).json() } as? JSONObject ?: return null
        return entry.getString("key") to entry.getString("text")
    }

    /** Every key of a dictionary, in the module's order. */
    fun dictionaryKeys(name: String): List<String> {
        val table = call { EbTable(EbNative.libraryKeys(it, name)) } ?: return emptyList()
        return (0 until table.rows).map { table.string(it, Eb.KEY_TEXT) }
    }

    /** Where a reference points in the module's versification: its first verse. */
    private fun place(name: String, reference: String): EbVerse? =
        EbVersification.verses(reference, info(name)?.versification ?: "").firstOrNull()

    // ---- Texts for the reader (encoded text: bytes ScriptureViewer's `ScriptureText(encoded)` reads)

    /** A chapter of a Bible or commentary (a SWORD module's, or a USFM Bible's by its name) parsed and presented for [options]:
     *  its introduction first, an empty or repeated entry left out, a commentary's verse numbers each on a line of its own; its
     *  identity the work, its versification, the book and the chapter. [book] is an OSIS id ("Ps"). Null when there is no such
     *  module, Bible, book or chapter, or the module is locked or in TEI. */
    fun text(name: String, book: String, chapter: Int, options: EbTextOptions): ByteArray? =
        call { EbNative.libraryText(it, name, book, chapter, options.bits) }

    /** A chapter by a reference ("Genesis 1", "1. Mose 1"), read as [readChapter] reads it, as [text] by book and chapter gives
     *  it. */
    fun text(name: String, reference: String, options: EbTextOptions): ByteArray? {
        val place = place(name, reference) ?: return null
        return text(name, place.book, place.chapter, options)
    }

    /** A dictionary's (or devotional's) entry, found as [readEntry] finds it, as the study pages show it; null when there is
     *  none. */
    fun entryText(name: String, key: String, options: EbTextOptions = EbTextOptions.NONE): ByteArray? =
        call { EbNative.libraryEntryText(it, name, key, options.bits) }

    /** What a commentary says on one verse, as the study pages show it; null when it says nothing on it. */
    fun commentaryText(name: String, book: String, chapter: Int, verse: Int, options: EbTextOptions = EbTextOptions.NONE): ByteArray? =
        call { EbNative.libraryCommentaryText(it, name, book, chapter, verse, options.bits) }

    /** What a commentary says on one verse of a chapter named by a reference ("Genesis 1"). */
    fun commentaryText(name: String, reference: String, verse: Int, options: EbTextOptions = EbTextOptions.NONE): ByteArray? {
        val place = place(name, reference) ?: return null
        return commentaryText(name, place.book, place.chapter, verse, options)
    }

    /** One verse with no number or heading around it (to quote it); null when the module has no text for it. */
    fun verseText(name: String, book: String, chapter: Int, verse: Int, options: EbTextOptions): ByteArray? =
        call { EbNative.libraryVerseText(it, name, book, chapter, verse, options.bits) }

    /** One verse by a reference ("John 3:16"), as [verseText] by book, chapter and verse gives it. */
    fun verseText(name: String, reference: String, options: EbTextOptions): ByteArray? {
        val place = place(name, reference) ?: return null
        return verseText(name, place.book, place.chapter, place.verse, options)
    }

    /** A USFM Bible's book files, versification and features; null when there is no such Bible. The first call for a Bible
     *  reads its files. */
    fun usfmBible(name: String): EbUsfmBibleInfo? =
        (call { EbNative.libraryUsfmBible(it, name).json() } as? JSONObject)?.let(EbUsfmBibleInfo::of)

    // ---- About

    /** The module's About page: its fields as the library works them out. */
    fun about(name: String, currentVersion: String? = null): List<EbAboutField> =
        EbAboutField.list(call { EbNative.libraryAbout(it, name, currentVersion).json() })

    // ---- Searching

    /** Whether a Bible or commentary (SWORD's or a USFM Bible) has a current search index. */
    fun hasSearchIndex(name: String): Boolean = call { EbNative.libraryHasIndex(it, name).json() } == true

    /** The bytes its current search index takes, or null when it has none. */
    fun searchIndexSize(name: String): Long? = (call { EbNative.libraryIndexSize(it, name).json() } as? Number)?.toLong()

    /**
     * Searches a Bible or commentary with a query as the apps' search sheets write it (&& all, || any, "a phrase", word* a
     * prefix, lemma:G25 a Strong's number). [bookReference] is the book for [EbSearchRange.BOOK] ("John 3" searches John). The
     * range and keys are read in [versification] (the module's own when empty). Null when it fails: no such module, not
     * searchable, or no index (build it first).
     */
    fun search(
        name: String, term: String, range: EbSearchRange = EbSearchRange.ALL, bookReference: String = "", versification: String = "",
    ): EbSearchResult? {
        val system = versification.ifEmpty { info(name)?.versification ?: "KJV" }
        val (kind, book) = when (range) {
            EbSearchRange.ALL -> Eb.RANGE_ALL to null
            EbSearchRange.OLD_TESTAMENT -> Eb.RANGE_OLD_TESTAMENT to null
            EbSearchRange.NEW_TESTAMENT -> Eb.RANGE_NEW_TESTAMENT to null
            EbSearchRange.BOOK -> Eb.RANGE_BOOK to (EbVersification.verses(bookReference, system).firstOrNull()?.book ?: return null)
        }
        val table = call { EbTable(EbNative.librarySearch(it, name, term, kind, book)) } ?: return null
        val names = EbVersification.books(system).associate { it.osis to it.displayName }
        return EbSearchResult((0 until table.rows).map { row ->
            val osis = table.string(row, Eb.HIT_BOOK)
            val chapter = table.cell(row, Eb.HIT_CHAPTER)
            val verse = table.cell(row, Eb.HIT_VERSE)
            EbSearchHit(osis, chapter, verse, table.cell(row, Eb.HIT_LAST_VERSE).takeIf { it != 0 }, table.cell(row, Eb.HIT_TITLE) != 0,
                "${names[osis] ?: osis} $chapter:$verse")
        })
    }

    /** Told the percentage of an index built so far. */
    fun interface ProgressListener {
        fun onProgress(percent: Int)
    }

    /**
     * Builds the module's search index in place of any it had (seconds: call it off the main thread); [progress] is told the
     * percentage done, and [cancelled] asked whether to stop (cancelled, nothing is kept). 0 on success, else the failure's
     * status (one of [Eb]'s ERR_ constants).
     */
    fun createSearchIndex(name: String, cancelled: (() -> Boolean)? = null, progress: ProgressListener? = null): Int {
        val stop = cancelled
        val listener = object : EbProgress {
            var last = -1

            override fun report(done: Long, total: Long) {
                if (total <= 0) return
                val percent = (minOf(done, total) * 100 / total).toInt()
                if (percent != last) {
                    last = percent
                    progress?.onProgress(percent)
                }
            }

            override fun cancelled(): Boolean = stop?.invoke() ?: false
        }
        return withHandle {
            try {
                EbNative.libraryBuildIndex(it, name, listener)
                Eb.OK
            } catch (e: EbException) {
                e.status
            }
        }
    }

    fun deleteSearchIndex(name: String) {
        call { EbNative.libraryDeleteIndex(it, name) }
    }

    /** "Did you mean …?": for each word of the query the index lacks, its closest words (at most [limit]). */
    fun suggestions(name: String, query: String, limit: Int = 5): List<EbSuggestion> =
        (call { EbNative.librarySuggestions(it, name, query, limit).json() } as? JSONArray).objects().map {
            EbSuggestion(it.getString("word"), it.optJSONArray("candidates").strings())
        }

    /** The query with the closest words put in for those the index lacks, or null when nothing is to change. */
    fun didYouMean(name: String, query: String): String? = call { EbNative.libraryDidYouMean(it, name, query).json() } as? String
}

// ---- JSON as org.json reads it (Android's own)

/** A call's JSON: a JSONObject, JSONArray, String, Boolean, Number, or null for JSON's null. */
internal fun ByteArray.json(): Any? = JSONTokener(String(this, Charsets.UTF_8)).nextValue().takeIf { it != JSONObject.NULL }

internal fun JSONObject.text(key: String): String? = if (isNull(key)) null else optString(key)

internal fun JSONArray?.objects(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }

internal fun JSONArray?.strings(): List<String> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { if (isNull(it)) null else optString(it) }
