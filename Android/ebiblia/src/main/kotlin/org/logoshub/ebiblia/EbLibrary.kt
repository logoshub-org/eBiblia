// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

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
    /** As [EbLanguage.code] writes it ("de"); "en" when the conf names none. */
    val language: String,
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
    /** A devotional whose days are chapters to read ([EbLibrary.readingChapters]). */
    val readingPlan: Boolean,
    /** What it takes installed, in bytes, as its conf says. */
    val installSize: Long?,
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
            language = o.getString("language"),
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
            readingPlan = o.optBoolean("readingPlan"),
            installSize = if (o.isNull("installSize")) null else o.getLong("installSize"),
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

/** A verse of a passage, with its words ([EbLibrary.passage]). */
data class EbPassageVerse(
    /** Where it is; a bridge is at its first verse, and named whole ("John 3:16-17"). */
    val verse: EbVerse,
    /** The last verse of a bridge, or null. */
    val lastVerse: Int?,
    /** The words alone (no headings, notes or markers). */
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

/** A USFM Bible as its repository's catalogue describes it. */
data class EbUsfmRecord(
    /** The repository's id for it, which names its download and its folder ("eng-kjv2006"). */
    val id: String,
    /** As the repository writes it ("deu"); [EbLanguage] names it. */
    val languageCode: String,
    /** The language in itself ("Deutsch"), as the repository says. */
    val languageName: String,
    /** In English ("German, Standard"). */
    val languageNameInEnglish: String,
    val title: String,
    val shortTitle: String,
    val description: String,
    val copyright: String,
    /** Its licence allows passing it on. */
    val redistributable: Boolean,
    /** "2026-12-02". */
    val updateDate: String,
    val oldTestamentBooks: Int,
    val newTestamentBooks: Int,
    val deuterocanonBooks: Int,
    val rightToLeft: Boolean,
    /** A versification chosen for it (one of `EbVersification.systems`), or null: the nearest to its books. */
    val chosenVersification: String? = null,
    /** The repository it came from; null for a Bible installed before this was recorded (eBible.org's). */
    val repositoryID: String? = null,
) {
    internal fun json(): String = JSONObject().apply {
        put("id", id); put("languageCode", languageCode); put("languageName", languageName)
        put("languageNameInEnglish", languageNameInEnglish); put("title", title); put("shortTitle", shortTitle)
        put("description", description); put("copyright", copyright); put("redistributable", redistributable)
        put("updateDate", updateDate); put("oldTestamentBooks", oldTestamentBooks); put("newTestamentBooks", newTestamentBooks)
        put("deuterocanonBooks", deuterocanonBooks); put("rightToLeft", rightToLeft)
        // left out when null
        putOpt("chosenVersification", chosenVersification); putOpt("repositoryID", repositoryID)
    }.toString()

    internal companion object {
        fun of(o: JSONObject) = EbUsfmRecord(
            o.getString("id"), o.getString("languageCode"), o.getString("languageName"), o.getString("languageNameInEnglish"),
            o.getString("title"), o.getString("shortTitle"), o.getString("description"), o.getString("copyright"),
            o.getBoolean("redistributable"), o.getString("updateDate"), o.getInt("oldTestamentBooks"), o.getInt("newTestamentBooks"),
            o.getInt("deuterocanonBooks"), o.getBoolean("rightToLeft"), o.text("chosenVersification"), o.text("repositoryID"))
    }
}

/** An installed USFM Bible: [name] is its folder's, the name it is read, searched and removed by; [record] its catalogue's
 *  record of it. */
data class EbUsfmBible(
    val name: String,
    val title: String,
    val shortName: String,
    val folder: String,
    val record: EbUsfmRecord,
) {
    internal companion object {
        fun of(o: JSONObject) = EbUsfmBible(
            o.getString("name"), o.getString("title"), o.getString("shortName"), o.getString("folder"),
            EbUsfmRecord.of(o.getJSONObject("record")))
    }
}

/** What a work is, by name ([EbLibrary.work]): a SWORD module or a USFM Bible, as a reader's module button and the lists name it. */
data class EbWork(
    val name: String,
    /** A USFM Bible (eBible.org's, or one uploaded), not a SWORD module. */
    val isUsfm: Boolean,
    /** A SWORD module's description (or its name); a USFM Bible's title. */
    val title: String,
    /** The name on a module button: a SWORD module's name; a USFM Bible's short name ("KJV2006" for "eng-kjv2006"). */
    val shortName: String,
) {
    internal companion object {
        fun of(o: JSONObject) = EbWork(o.getString("name"), o.getBoolean("usfm"), o.getString("title"), o.getString("shortName"))
    }
}

/** Where a Strong's number or a morphology code is explained ([EbLibrary.lexicon]). */
data class EbLexiconEntry(
    /** The number or code as it is shown: "H7225", "N-NSF". Bare digits are a Greek number. */
    val title: String,
    /** The feature of the modules that explain it: "GreekDef", "HebrewDef", "GreekParse" or "HebrewParse"; null when no module
     *  explains its kind (Strong's tense numbers). */
    val feature: String?,
    /** The installed lexicons looked in: none when none of the kind is installed. */
    val modules: List<String>,
    /** The first that has it, and its [key] there; null when none has. */
    val module: String?,
    val key: String?,
)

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

    /** A text call's encoded text, read; null when the call fails. */
    private fun read(body: (Long) -> ByteArray): EbScriptureText? = call(body)?.let(EbScriptureText::fromEncoded)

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

    /** The modules that declare a feature ("GreekDef", "HebrewDef", "GreekParse"), by name. */
    fun modulesWithFeature(feature: String): List<EbModuleInfo> = modules().filter { hasFeature(it.name, feature) }

    /** The installed USFM Bibles, by title. */
    fun usfmBibles(): List<EbUsfmBible> = (call { EbNative.libraryUsfmBibles(it).json() } as? JSONArray).objects().map(EbUsfmBible::of)

    /** What the work of that name is: a SWORD module first, as everywhere a work is found by name, else a USFM Bible. Null when
     *  neither is installed. */
    fun work(name: String): EbWork? = (call { EbNative.libraryWork(it, name).json() } as? JSONObject)?.let(EbWork::of)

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

    /** The verses a [reference] names in a Bible or commentary (SWORD's or USFM), each with its words alone, in the reference's
     *  order: one verse, or a whole list ("Ps 2:1; 3:4-6, 8; Mt 5:3", "Gen.1.1 Gen.1.2"). It is read in the work's own books, named
     *  in [EbVersification.locale] or in English, and in a USFM Bible also as that Bible names them. [from] is where the reference
     *  is written ("Judges 6:17"), for one that begins with no book ("8:2; 1Sa 14:9"). A verse the work has no words for is left
     *  out; at most [limit] are given. Null when there is no such Bible or commentary, or it cannot be read. */
    fun passage(name: String, reference: String, from: String? = null, limit: Int? = null): List<EbPassageVerse>? {
        val found = call {
            EbNative.libraryPassage(it, name, reference, from, limit?.coerceAtLeast(1) ?: 0, EbVersification.locale).json()
        } as? JSONArray ?: return null
        return found.objects().map {
            EbPassageVerse(EbVerse.from(it.getJSONObject("verse")), if (it.isNull("lastVerse")) null else it.getInt("lastVerse"),
                it.getString("text"))
        }
    }

    /** An entry of a dictionary-like module, found as SWORD finds it (case aside; Strong's numbers with or without their
     *  zeros): the key as the module names it, and the entry in its markup. */
    fun readEntry(name: String, key: String): Pair<String, String>? {
        val entry = call { EbNative.libraryEntry(it, name, key).json() } as? JSONObject ?: return null
        return entry.getString("key") to entry.getString("text")
    }

    /** The keys of a dictionary, in the module's order, as they are shown ("Aaron", "03588", "N-NSF"): with [matching], those that
     *  hold it, case and accents aside. Every call that takes a key takes one of these. */
    fun dictionaryKeys(name: String, matching: String? = null): List<String> {
        val table = call { EbTable(EbNative.libraryKeys(it, name, matching)) } ?: return emptyList()
        return (0 until table.rows).map { table.string(it, Eb.KEY_TEXT) }
    }

    /** What a dictionary's key stands for, to show beside it in a list: the word a Strong's number ("03588") numbers, or the first
     *  line of what a module of morphology codes says of a code, whole. Null for any other key. It reads the entry, so ask only for
     *  the keys on screen. */
    fun keyMeaning(name: String, key: String): String? = call { EbNative.libraryKeyMeaning(it, name, key).json() } as? String

    /** The installed lexicon that explains a Strong's number or a morphology code, given as a text's word carries it
     *  ("strong:H7225", "G3056", "robinson:N-NSF"): its entry is [entryText]'s, of the module and key found. [preferred] are looked
     *  in first (the reader's choice, the app's own), then every other lexicon of the kind. Null for a token that is neither. */
    fun lexicon(token: String, preferred: List<String> = emptyList()): EbLexiconEntry? {
        val found = call { EbNative.libraryLexicon(it, token, JSONArray(preferred).toString()).json() } as? JSONObject ?: return null
        return EbLexiconEntry(found.getString("title"), found.text("feature"), found.optJSONArray("modules").strings(), found.text("module"),
            found.text("key"))
    }

    /** What a tap leads to (a target [EbScriptureText.tapTarget] gave, or one made by hand: only its kind and key are needed): a
     *  Strong's number or a morphology code, the first lexicon that has it, or why none does; a word, each of its numbers and
     *  codes in one text; a note, its words and the verses its references name; a cross-reference or a reference, its verses (at
     *  most 40) each a link to it; a dictionary's link, its entry; a web, search or bible link, itself to open. Null when it
     *  leads nowhere (a verse number, a passage with no verses). */
    fun study(target: EbTapTarget, settings: EbStudySettings = EbStudySettings()): EbStudyAnswer? =
        (call { EbNative.libraryStudy(it, target.json().toString(), settings.json()).json() } as? JSONObject)?.let(EbStudyAnswer::of)

    /** What a commentary says on one verse ([book] an OSIS id), titled by the module and the verse ("MHC John 3:16"), or the
     *  settings' noCommentary words when it says nothing there. Null when there is no such module or book. */
    fun studyCommentary(name: String, book: String, chapter: Int, verse: Int, settings: EbStudySettings = EbStudySettings()): EbStudyAnswer? =
        (call { EbNative.libraryStudyCommentary(it, name, book, chapter, verse, settings.json()).json() } as? JSONObject)
            ?.let(EbStudyAnswer::of)

    /** Where a reference points in the module's versification: its first verse. */
    private fun place(name: String, reference: String): EbVerse? =
        EbVersification.verses(reference, info(name)?.versification).firstOrNull()

    // ---- Texts for the reader

    /** A chapter of a Bible or commentary (a SWORD module's, or a USFM Bible's by its name) parsed and presented for [options]:
     *  its introduction first, an empty or repeated entry left out, a commentary's verse numbers each on a line of its own; its
     *  identity the work, its versification, the book and the chapter. [book] is an OSIS id ("Ps"). Null when there is no such
     *  module, Bible, book or chapter, or the module is locked or in TEI. */
    fun text(name: String, book: String, chapter: Int, options: EbTextOptions): EbScriptureText? =
        read { EbNative.libraryText(it, name, book, chapter, options.bits) }

    /** A chapter by a reference ("Genesis 1", "1. Mose 1"), read as [readChapter] reads it, as [text] by book and chapter gives
     *  it. */
    fun text(name: String, reference: String, options: EbTextOptions): EbScriptureText? {
        val place = place(name, reference) ?: return null
        return text(name, place.book, place.chapter, options)
    }

    /** A dictionary's (or devotional's) entry, found as [readEntry] finds it, as the study pages show it; null when there is
     *  none. */
    fun entryText(name: String, key: String, options: EbTextOptions = EbTextOptions.NONE): EbScriptureText? =
        read { EbNative.libraryEntryText(it, name, key, options.bits) }

    /** What a commentary says on one verse, as the study pages show it; null when it says nothing on it. */
    fun commentaryText(name: String, book: String, chapter: Int, verse: Int, options: EbTextOptions = EbTextOptions.NONE): EbScriptureText? =
        read { EbNative.libraryCommentaryText(it, name, book, chapter, verse, options.bits) }

    /** What a commentary says on one verse of a chapter named by a reference ("Genesis 1"). */
    fun commentaryText(name: String, reference: String, verse: Int, options: EbTextOptions = EbTextOptions.NONE): EbScriptureText? {
        val place = place(name, reference) ?: return null
        return commentaryText(name, place.book, place.chapter, verse, options)
    }

    /** One verse with no number or heading around it (to quote it); null when the module has no text for it. */
    fun verseText(name: String, book: String, chapter: Int, verse: Int, options: EbTextOptions): EbScriptureText? =
        read { EbNative.libraryVerseText(it, name, book, chapter, verse, options.bits) }

    /** One verse by a reference ("John 3:16"), as [verseText] by book, chapter and verse gives it. */
    fun verseText(name: String, reference: String, options: EbTextOptions): EbScriptureText? {
        val place = place(name, reference) ?: return null
        return verseText(name, place.book, place.chapter, place.verse, options)
    }

    /** A USFM Bible's book files, versification and features; null when there is no such Bible. The first call for a Bible
     *  reads its files. */
    fun usfmBible(name: String): EbUsfmBibleInfo? =
        (call { EbNative.libraryUsfmBible(it, name).json() } as? JSONObject)?.let(EbUsfmBibleInfo::of)

    /** The chapter [by] chapters on from a reference's ("John 3"; -1 the one before, 0 the chapter itself) in a Bible's or
     *  commentary's books, across their boundaries and over the chapters a USFM Bible lacks. The reference may name its book in
     *  [EbVersification.locale], in English or by its OSIS id. Null past either end, and when the work has no such book. */
    fun step(name: String, reference: String, by: Int): EbWorkChapter? {
        val found = call { EbNative.libraryStep(it, name, reference, by, EbVersification.locale).json() } as? JSONObject ?: return null
        return EbWorkChapter.of(found)
    }

    /** The chapters of a Bible or commentary a [reference] names ("Genesis 4-7", "Ps 1; 3:2"), each once, in the order it names
     *  them; read as [passage] reads it. */
    fun chapters(name: String, reference: String): List<EbWorkChapter> =
        (call { EbNative.libraryChapters(it, name, reference, EbVersification.locale).json() } as? JSONArray).objects().map(EbWorkChapter::of)

    /** The chapters of [bible] a reading plan's day ([key], "11.10") sends the reader to, each once, in order; empty when its entry
     *  names none. Null when there is no such plan, day or Bible. */
    fun readingChapters(plan: String, key: String, bible: String): List<EbWorkChapter>? {
        val found = call { EbNative.libraryReading(it, plan, key, bible, EbVersification.locale).json() } as? JSONArray ?: return null
        return found.objects().map(EbWorkChapter::of)
    }

    // ---- About

    /** The module's About page: its fields as the library works them out. */
    fun about(name: String, currentVersion: String? = null): List<EbAboutField> =
        EbAboutField.list(call { EbNative.libraryAbout(it, name, currentVersion).json() })

    // ---- Searching

    /** Whether a Bible or commentary (SWORD's or a USFM Bible) has a current search index. */
    fun hasSearchIndex(name: String): Boolean = call { EbNative.libraryHasIndex(it, name).json() } == true

    /** The bytes its current search index takes, or null when it has none. */
    fun searchIndexSize(name: String): Long? = (call { EbNative.libraryIndexSize(it, name).json() } as? Number)?.toLong()

    /** Searches a Bible or commentary: the verses found, in the work's order; a psalm's title only when its verse is not found
     *  too. Null when it fails: no such module, not searchable, no index (build it first), or a range's book it does not have. */
    fun search(name: String, search: EbSearch, range: EbSearchRange = EbSearchRange.All): List<EbSearchHit>? {
        val (kind, book) = when (range) {
            EbSearchRange.All -> Eb.RANGE_ALL to null
            EbSearchRange.OldTestament -> Eb.RANGE_OLD_TESTAMENT to null
            EbSearchRange.NewTestament -> Eb.RANGE_NEW_TESTAMENT to null
            is EbSearchRange.Book -> Eb.RANGE_BOOK to range.reference
        }
        val table = call { EbTable(EbNative.librarySearch(it, name, search.text, search.how, kind, book, EbVersification.locale)) }
            ?: return null
        return (0 until table.rows).map { row ->
            EbSearchHit(table.string(row, Eb.HIT_BOOK), table.cell(row, Eb.HIT_CHAPTER), table.cell(row, Eb.HIT_VERSE),
                table.cell(row, Eb.HIT_LAST_VERSE).takeIf { it != 0 }, table.cell(row, Eb.HIT_TITLE) != 0,
                table.string(row, Eb.HIT_TEXT), table.string(row, Eb.HIT_ENGLISH_TEXT))
        }
    }

    /** Where the words a search finds are in a chapter's text, as [text] gives it for the same [options]: to mark them when a
     *  result is opened. A word or its possessive, not a longer word; the whole of a word whose beginning was typed; a phrase
     *  where its words follow one another; the words that carry a Strong's number. Nothing in headings and notes, which are not
     *  searched. Empty when there is nothing to mark, or no such chapter. No index is needed. */
    fun searchMarks(name: String, book: String, chapter: Int, options: EbTextOptions, search: EbSearch): List<EbTextRange> {
        val table = call {
            EbTable(EbNative.librarySearchMarks(it, name, book, chapter, options.bits, search.text, search.how))
        } ?: return emptyList()
        return (0 until table.rows).map { EbTextRange(table.cell(it, Eb.MARK_START), table.cell(it, Eb.MARK_LENGTH)) }
    }

    /** The marks in a chapter named by a reference ("John 3"), read as [text] reads it. */
    fun searchMarks(name: String, reference: String, options: EbTextOptions, search: EbSearch): List<EbTextRange> {
        val place = place(name, reference) ?: return emptyList()
        return searchMarks(name, place.book, place.chapter, options, search)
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

    /** "Did you mean …?": for each whole word of a search the index lacks, its closest words (at most [limit]). */
    fun suggestions(name: String, search: EbSearch, limit: Int = 5): List<EbSuggestion> =
        (call { EbNative.librarySuggestions(it, name, search.text, search.how, limit).json() } as? JSONArray).objects().map {
            EbSuggestion(it.getString("word"), it.optJSONArray("candidates").strings())
        }

    /** What was typed with the closest words put in for those the index lacks, the rest as it was, to search the same way; null
     *  when nothing is to change. */
    fun didYouMean(name: String, search: EbSearch): String? =
        call { EbNative.libraryDidYouMean(it, name, search.text, search.how).json() } as? String
}

// ---- JSON as org.json reads it (Android's own)

/** A call's JSON: a JSONObject, JSONArray, String, Boolean, Number, or null for JSON's null. */
internal fun ByteArray.json(): Any? = JSONTokener(String(this, Charsets.UTF_8)).nextValue().takeIf { it != JSONObject.NULL }

internal fun JSONObject.text(key: String): String? = if (isNull(key)) null else optString(key)

internal fun JSONArray?.objects(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }

internal fun JSONArray?.strings(): List<String> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { if (isNull(it)) null else optString(it) }
