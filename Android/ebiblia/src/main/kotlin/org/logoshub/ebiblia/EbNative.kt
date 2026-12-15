// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * eBiblia's C interface (`crates/ebiblia/include/ebiblia.h`) for Kotlin: a native method per call, with the same
 * arguments (handles are Longs, a String? may be null) and the call's result as bytes: JSON (UTF-8), or for the four bulky
 * calls ([libraryChapter], [libraryKeys], [libraryVerseTexts], [librarySearch], [librarySearchMarks], [textBlocks]) a table, read with [EbTable]. A failure
 * throws [EbException] with the status and the error's JSON. What each call gives is in the header. The typed API is built
 * on this; use that.
 *
 * Handles may be used from any thread, by several at once. Long calls (installing, building an index, refreshing a
 * source) run on the calling thread: call them off the main thread. A handle must not be closed while a call on it runs.
 */
object EbNative {
    init {
        System.loadLibrary("ebiblia")
    }

    @JvmStatic external fun version(): String

    // ---- The library

    /** Opens the library in [root] (mods.d and modules), with the USFM Bibles in [usfm] and the search indexes in [indexes]. */
    @JvmStatic external fun libraryOpen(root: String, usfm: String?, indexes: String?): Long
    @JvmStatic external fun libraryClose(library: Long)
    @JvmStatic external fun libraryReload(library: Long): ByteArray
    @JvmStatic external fun libraryModules(library: Long): ByteArray
    @JvmStatic external fun libraryModule(library: Long, name: String): ByteArray
    @JvmStatic external fun libraryHasFeature(library: Long, name: String, feature: String): ByteArray
    @JvmStatic external fun libraryConfigEntry(library: Long, name: String, key: String): ByteArray
    @JvmStatic external fun libraryAbout(library: Long, name: String, current: String?): ByteArray
    @JvmStatic external fun librarySetCipherKey(library: Long, name: String, key: String?): ByteArray
    @JvmStatic external fun libraryInstallFolder(library: Long, folder: String): ByteArray
    @JvmStatic external fun libraryInstallZip(library: Long, zip: String): ByteArray
    @JvmStatic external fun libraryInstallUpload(library: Long, zip: String, file: String?, catalogue: String?): ByteArray
    @JvmStatic external fun libraryRemove(library: Long, name: String): ByteArray
    @JvmStatic external fun libraryUsfmBibles(library: Long): ByteArray
    @JvmStatic external fun libraryWork(library: Long, name: String): ByteArray

    // ---- Reading

    @JvmStatic external fun libraryChapter(library: Long, name: String, book: String, chapter: Int): ByteArray
    @JvmStatic external fun libraryEntry(library: Long, name: String, key: String): ByteArray
    /** The texts for the reader ([libraryText] and the next three): encoded text, which [EbScriptureText.fromEncoded] reads;
     *  `options` a sum of [Eb]'s OPTION_ constants. */
    @JvmStatic external fun libraryText(library: Long, name: String, book: String, chapter: Int, options: Int): ByteArray
    @JvmStatic external fun libraryEntryText(library: Long, name: String, key: String, options: Int): ByteArray
    @JvmStatic external fun libraryCommentaryText(library: Long, name: String, book: String, chapter: Int, verse: Int, options: Int): ByteArray
    @JvmStatic external fun libraryVerseText(library: Long, name: String, book: String, chapter: Int, verse: Int, options: Int): ByteArray
    @JvmStatic external fun libraryUsfmBible(library: Long, name: String): ByteArray
    @JvmStatic external fun libraryStep(library: Long, name: String, reference: String, by: Int, locale: String?): ByteArray
    @JvmStatic external fun libraryChapters(library: Long, name: String, reference: String, locale: String?): ByteArray
    @JvmStatic external fun libraryReading(library: Long, name: String, key: String, bible: String, locale: String?): ByteArray
    @JvmStatic external fun libraryKeys(library: Long, name: String, matching: String?): ByteArray
    @JvmStatic external fun libraryKeyMeaning(library: Long, name: String, key: String): ByteArray
    /** [preferred] is a JSON array of module names, or null. */
    @JvmStatic external fun libraryLexicon(library: Long, token: String, preferred: String?): ByteArray
    @JvmStatic external fun libraryStudy(library: Long, target: String, settings: String?): ByteArray
    @JvmStatic external fun libraryStudyCommentary(library: Long, name: String, book: String, chapter: Int, verse: Int, settings: String?): ByteArray
    @JvmStatic external fun libraryVerseTexts(library: Long, name: String, book: String, chapter: Int): ByteArray
    @JvmStatic external fun libraryPassage(library: Long, name: String, reference: String, from: String?, limit: Int,
        locale: String?): ByteArray

    // ---- The text's rules: each over a text's encoded bytes, as the texts above give them; no handle, any thread

    @JvmStatic external fun textTap(encoded: ByteArray, offset: Int): ByteArray
    @JvmStatic external fun textCopied(encoded: ByteArray, start: Long, length: Long): ByteArray
    @JvmStatic external fun textCopiedVerse(encoded: ByteArray, verse: Int): ByteArray
    /** [highlights] is a JSON array of `{"verse"}` or `{"start", "length"}`, each with its `"style"`. */
    @JvmStatic external fun textHighlights(encoded: ByteArray, highlights: String): ByteArray
    /** [sheet] is a style sheet's JSON, as [styleSheetClassic] gives it, or null for that one. */
    @JvmStatic external fun textBlocks(encoded: ByteArray, sheet: String?): ByteArray
    @JvmStatic external fun textProblems(encoded: ByteArray): ByteArray
    @JvmStatic external fun textJson(encoded: ByteArray): ByteArray
    /** Encoded text from a text's JSON. */
    @JvmStatic external fun textFromJson(json: String): ByteArray
    /** Encoded text: [role] a paragraph role's name ("s1"). */
    @JvmStatic external fun textPrependingHeading(encoded: ByteArray, heading: String, role: String): ByteArray
    /** Encoded text: a detail pane's sections, as many [titles] as [texts]. */
    @JvmStatic external fun textCombined(titles: Array<String?>, texts: Array<ByteArray>): ByteArray
    @JvmStatic external fun styleSheetClassic(): ByteArray

    // ---- Search

    @JvmStatic external fun libraryHasIndex(library: Long, name: String): ByteArray
    @JvmStatic external fun libraryIndexSize(library: Long, name: String): ByteArray
    @JvmStatic external fun libraryBuildIndex(library: Long, name: String, progress: EbProgress?): ByteArray
    @JvmStatic external fun libraryDeleteIndex(library: Long, name: String): ByteArray
    /** What was [typed], taken as [how] says (a sum of [Eb]'s SEARCH_ constants), in a [range] (one of its RANGE_ constants; the
     *  [book] of a reference for [Eb.RANGE_BOOK]). */
    @JvmStatic external fun librarySearch(library: Long, name: String, typed: String, how: Int, range: Int, book: String?,
        locale: String?): ByteArray
    @JvmStatic external fun librarySearchMarks(library: Long, name: String, book: String, chapter: Int, options: Int, typed: String,
        how: Int): ByteArray
    @JvmStatic external fun librarySuggestions(library: Long, name: String, typed: String, how: Int, limit: Int): ByteArray
    @JvmStatic external fun libraryDidYouMean(library: Long, name: String, typed: String, how: Int): ByteArray

    // ---- Versifications, book names and references

    @JvmStatic external fun versificationSystems(): ByteArray
    @JvmStatic external fun versificationBooks(system: String?, locale: String?): ByteArray
    @JvmStatic external fun locales(): ByteArray
    /** [preferred] is a JSON array of language tags, the first preferred first. */
    @JvmStatic external fun localeChoose(preferred: String): ByteArray
    @JvmStatic external fun verses(reference: String, system: String?, locale: String?): ByteArray
    @JvmStatic external fun reference(text: String, locale: String?): ByteArray
    @JvmStatic external fun referenceTitle(text: String): ByteArray
    @JvmStatic external fun referenceCopyLine(chapter: String, firstVerse: Int, lastVerse: Int, module: String?): ByteArray
    @JvmStatic external fun language(code: String): ByteArray

    // ---- Downloads

    /** Opens the installer of the sources kept in [folder], with the app's [configuration] of them, fetching through [fetcher] (kept until [installerClose]). */
    @JvmStatic external fun installerOpen(folder: String, configuration: String?, fetcher: EbFetcher?): Long
    @JvmStatic external fun installerClose(installer: Long)
    @JvmStatic external fun installerSources(installer: Long): ByteArray
    @JvmStatic external fun installerAddSource(installer: Long, source: String): ByteArray
    @JvmStatic external fun installerRemoveSource(installer: Long, caption: String): ByteArray
    @JvmStatic external fun installerResetSources(installer: Long): ByteArray
    @JvmStatic external fun installerRefreshSources(installer: Long, progress: EbProgress?): ByteArray
    @JvmStatic external fun installerRefresh(installer: Long, caption: String, progress: EbProgress?): ByteArray
    @JvmStatic external fun installerOffered(installer: Long, caption: String, library: Long): ByteArray
    @JvmStatic external fun installerOfferedModule(installer: Long, caption: String, name: String, library: Long): ByteArray
    @JvmStatic external fun installerOfferedConfigEntry(installer: Long, caption: String, name: String, key: String): ByteArray
    @JvmStatic external fun installerOfferedAbout(installer: Long, caption: String, name: String, current: String?): ByteArray
    @JvmStatic external fun installerInstall(installer: Long, caption: String, name: String, library: Long, progress: EbProgress?): ByteArray
    @JvmStatic external fun installerUsfmCatalogue(installer: Long, source: String, refresh: Boolean, progress: EbProgress?): ByteArray
    @JvmStatic external fun installerUsfmSize(installer: Long, source: String, id: String): ByteArray
    @JvmStatic external fun installerInstallUsfm(installer: Long, source: String, record: String, library: Long, progress: EbProgress?): ByteArray

    // ---- Bookmarks

    /** Opens the bookmarks in [file], the Marks folder named [marksFolderName] when it is made. */
    @JvmStatic external fun bookmarksOpen(file: String, marksFolderName: String): Long
    @JvmStatic external fun bookmarksClose(bookmarks: Long)
    @JvmStatic external fun bookmarksReadOnly(bookmarks: Long): ByteArray
    @JvmStatic external fun bookmarksItems(bookmarks: Long): ByteArray
    @JvmStatic external fun bookmarksItem(bookmarks: Long, id: String): ByteArray
    @JvmStatic external fun bookmarksChildren(bookmarks: Long, folder: String?): ByteArray
    @JvmStatic external fun bookmarksPath(bookmarks: Long, folder: String?): ByteArray
    @JvmStatic external fun bookmarksMarks(bookmarks: Long, book: String, chapter: Int): ByteArray
    @JvmStatic external fun bookmarksAdd(bookmarks: Long, item: String): ByteArray
    @JvmStatic external fun bookmarksEdit(bookmarks: Long, id: String, changes: String): ByteArray
    @JvmStatic external fun bookmarksOpened(bookmarks: Long, id: String): ByteArray
    @JvmStatic external fun bookmarksRemove(bookmarks: Long, id: String): ByteArray
    @JvmStatic external fun bookmarksMove(bookmarks: Long, folder: String?, from: Int, to: Int): ByteArray
    @JvmStatic external fun bookmarksReplace(bookmarks: Long, items: String): ByteArray

    /** Opens the history in [file]. */
    @JvmStatic external fun historyOpen(file: String): Long
    @JvmStatic external fun historyClose(history: Long)
    @JvmStatic external fun historyReadOnly(history: Long): ByteArray
    @JvmStatic external fun historyEntries(history: Long): ByteArray
    @JvmStatic external fun historyAdd(history: Long, reference: String, module: String?): ByteArray
    @JvmStatic external fun historyRemove(history: Long, index: Int): ByteArray
    @JvmStatic external fun historyClear(history: Long): ByteArray

    /** Opens the days read in [file]. */
    @JvmStatic external fun readingProgressOpen(file: String): Long
    @JvmStatic external fun readingProgressClose(days: Long)
    @JvmStatic external fun readingProgressReadOnly(days: Long): ByteArray
    @JvmStatic external fun readingProgressIsRead(days: Long, module: String, day: String): ByteArray
    @JvmStatic external fun readingProgressDays(days: Long, module: String): ByteArray
    @JvmStatic external fun readingProgressCount(days: Long, module: String): ByteArray
    @JvmStatic external fun readingProgressSet(days: Long, module: String, day: String, read: Int): ByteArray
    @JvmStatic external fun readingProgressClear(days: Long, module: String): ByteArray
}

/** The header's constants. */
object Eb {
    const val OK = 0
    const val ERR_ARGUMENT = -1
    const val ERR_NOT_FOUND = -2
    const val ERR_LOCKED = -3
    const val ERR_WRONG_KEY = -4
    const val ERR_UNSUPPORTED = -5
    const val ERR_IO = -6
    const val ERR_CANCELLED = -7
    const val ERR_FETCH = -8
    const val ERR_CORRUPT = -9
    const val ERR_NO_INDEX = -10
    const val ERR_PANIC = -99

    const val RANGE_ALL = 0
    const val RANGE_OLD_TESTAMENT = 1
    const val RANGE_NEW_TESTAMENT = 2
    const val RANGE_BOOK = 3

    /** How what was typed is taken, a sum: all the words (0), any of them, or one phrase; and the rest. */
    const val SEARCH_ANY_WORD = 1
    const val SEARCH_PHRASE = 2
    const val SEARCH_WORD_STARTS = 4
    const val SEARCH_STRONGS = 8

    /** What [EbFetcher.fetch] returns: these, or the HTTP status of an answer that is an error (400 and above). */
    const val FETCH_OK = 0
    const val FETCH_CANCELLED = -1
    const val FETCH_TIMED_OUT = -2
    const val FETCH_DENIED = -3
    const val FETCH_FAILED = -10

    /** The tables' columns: [EbNative.libraryChapter]'s ... */
    const val CHAPTER_VERSE = 0
    const val CHAPTER_TEXT = 1
    const val CHAPTER_LINKED = 3
    const val CHAPTER_COLUMNS = 4

    /** ... [EbNative.libraryKeys]' ... */
    const val KEY_TEXT = 0
    const val KEY_COLUMNS = 2

    /** ... [EbNative.libraryVerseTexts]' ... */
    const val VERSE_VERSE = 0
    const val VERSE_LAST_VERSE = 1
    const val VERSE_TITLE = 2
    const val VERSE_TEXT = 3
    const val VERSE_COLUMNS = 5

    /** The reader's options for [EbNative.libraryText] and the other texts: what to show, and which marks to keep. */
    const val OPTION_HEADINGS = 1
    const val OPTION_FOOTNOTES = 2
    const val OPTION_CROSS_REFERENCES = 4
    const val OPTION_STRONGS = 8
    const val OPTION_MORPHOLOGY = 16
    const val OPTION_RED_LETTER = 32
    const val OPTION_VERSE_PER_LINE = 64
    const val OPTION_GREEK_ACCENTS = 128
    const val OPTION_HEBREW_POINTS = 256
    const val OPTION_CANTILLATION = 512

    /** ... [EbNative.librarySearch]'s ... */
    const val HIT_BOOK = 0
    const val HIT_CHAPTER = 2
    const val HIT_VERSE = 3
    const val HIT_LAST_VERSE = 4
    const val HIT_TITLE = 5
    const val HIT_TEXT = 6
    const val HIT_ENGLISH_TEXT = 8
    const val HIT_COLUMNS = 10

    /** ... and [EbNative.librarySearchMarks]'. */
    const val MARK_START = 0
    const val MARK_LENGTH = 1
    const val MARK_COLUMNS = 2

    /** [EbNative.textBlocks]': a paragraph's start and length, its role's name (a string), and the space above and below it
     *  in em, each a double as two cells (its bits, the low 32 first). */
    const val BLOCK_START = 0
    const val BLOCK_LENGTH = 1
    const val BLOCK_ROLE = 2
    const val BLOCK_SPACE_BEFORE = 4
    const val BLOCK_SPACE_AFTER = 6
    const val BLOCK_COLUMNS = 8
}

/**
 * A bulky result laid out flat (the header's `eb_table`): `rows` and `columns`, then the cells row by row, then the UTF-8
 * text their string cells point into, little-endian. A string is two cells, its start and length in the text; it is
 * decoded only when asked for. The columns are [Eb]'s CHAPTER_, KEY_, VERSE_, HIT_ and MARK_ constants.
 */
class EbTable(private val bytes: ByteArray) {
    private val buffer: ByteBuffer = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
    val rows: Int = buffer.getInt(0)
    val columns: Int = buffer.getInt(4)
    private val text = 8 + 4 * rows * columns

    init {
        require(rows >= 0 && columns >= 0 && text <= bytes.size) { "not a table" }
    }

    /** A number cell. */
    fun cell(row: Int, column: Int): Int {
        if (row !in 0 until rows || column !in 0 until columns) throw IndexOutOfBoundsException("cell $row, $column")
        return buffer.getInt(8 + 4 * (row * columns + column))
    }

    /** A string: the cell at [column] and the next (start and length in the text). */
    fun string(row: Int, column: Int): String =
        String(bytes, text + cell(row, column), cell(row, column + 1), Charsets.UTF_8)
}

/** A call that failed: its [status] (one of [Eb]'s ERR_ constants) and its JSON (`{"error", "message", ...}`). */
class EbException(@JvmField val status: Int, @JvmField val json: ByteArray) :
    Exception("eBiblia status $status: ${String(json, Charsets.UTF_8)}")

/**
 * What a long call reports to and asks whether to stop, on the thread that made the call. A [report] that throws is ignored;
 * a [cancelled] that throws stops the call.
 */
interface EbProgress {
    /** Done so far and in all: bytes for a download, chapters or books for an index; [total] 0 when not known. */
    fun report(done: Long, total: Long) {}

    fun cancelled(): Boolean = false
}

/**
 * The app's HTTP: [fetch] fetches one URL completely, following redirects, on the thread that called the
 * installer, giving the body to [EbFetchCall.append]. Returns [Eb.FETCH_OK], another FETCH_ constant, or the HTTP status of an
 * answer that is an error. A fetch that throws is a failed request, the exception's text its message.
 */
interface EbFetcher {
    fun fetch(url: String, call: EbFetchCall): Int

    /** The size of what [url] would give (an HTTP HEAD), or -1 when the server does not say. */
    fun size(url: String): Long = -1
}

/** One request in progress, handed to [EbFetcher.fetch]: valid only until it returns. */
class EbFetchCall internal constructor(@Volatile private var address: Long) {
    /** Adds [length] bytes of [bytes] to the body, in order: false when the reader has cancelled (stop, and return [Eb.FETCH_CANCELLED]). */
    fun append(bytes: ByteArray, length: Int = bytes.size): Boolean = appendNative(live(), bytes, length)

    /** The bytes received so far and in all ([total] below 0 when the server has not said). */
    fun progress(done: Long, total: Long) = progressNative(address, done, total)

    /** True when the reader has cancelled, or the request is over. */
    fun cancelled(): Boolean = cancelledNative(address)

    /** Says why the request failed, before [EbFetcher.fetch] returns [Eb.FETCH_FAILED]. */
    fun fail(message: String) = failNative(address, message)

    /** Called by the library when [EbFetcher.fetch] has returned: the request can no longer be reached. */
    fun close() {
        address = 0
    }

    private fun live(): Long = address.also { check(it != 0L) { "the request is over" } }

    private external fun appendNative(call: Long, bytes: ByteArray, length: Int): Boolean
    private external fun progressNative(call: Long, done: Long, total: Long)
    private external fun cancelledNative(call: Long): Boolean
    private external fun failNative(call: Long, message: String)
}
