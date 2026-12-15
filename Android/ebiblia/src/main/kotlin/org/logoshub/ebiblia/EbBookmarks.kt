// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

import java.util.UUID
import java.util.concurrent.locks.ReentrantReadWriteLock
import kotlin.concurrent.read
import kotlin.concurrent.write
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

/** A place in a Bible, as the reader's records keep it (a bookmark's, a history entry's): a verse, or a run of verses in one
 *  chapter. [book] is the OSIS id ("1Sam"), or the book's name where it has none. */
data class EbPlace(val book: String, val chapter: Int, val firstVerse: Int, val lastVerse: Int = firstVerse) {
    internal fun json(): JSONObject = JSONObject().put("book", book).put("chapter", chapter).put("firstVerse", firstVerse)
        .put("lastVerse", lastVerse)

    internal companion object {
        fun of(o: JSONObject) =
            EbPlace(o.getString("book"), o.getInt("chapter"), o.getInt("firstVerse"), o.getInt("lastVerse"))
    }
}

/** A bookmark, or a folder of them. */
data class EbBookmarkItem(
    val id: String,
    val name: String,
    /** The folder it is in; null at the top. */
    val parent: String?,
    /** A folder's highlight colour ("#RRGGBB"), or null. */
    val colour: String?,
    /** The place a bookmark marks; null for a folder. */
    val reference: EbPlace?,
    /** When it was made, and when a bookmark was last opened: seconds since 1970. */
    val added: Long,
    val accessed: Long,
) {
    val isFolder: Boolean get() = reference == null

    internal fun json(): JSONObject = JSONObject().put("type", if (isFolder) "folder" else "bookmark").put("id", id).put("name", name)
        .put("parent", parent).put("colour", colour).put("reference", reference?.json()).put("added", added).put("accessed", accessed)

    internal companion object {
        fun of(o: JSONObject) = EbBookmarkItem(o.getString("id"), o.getString("name"), o.text("parent"), o.text("colour"),
            o.optJSONObject("reference")?.let { EbPlace.of(it) }, o.getLong("added"), o.getLong("accessed"))
    }
}

/** A verse a bookmark marks, in its folder's colour (null when it has none). */
data class EbBookmarkMark(val verse: Int, val colour: String?)

/** Thrown when a name may not be used; nothing was changed. */
class EbBookmarkRefused(val reason: Reason) : Exception("refused: $reason") {
    enum class Reason {
        /** Another item in the folder has the name. */
        DUPLICATE,
        /** A folder's name holds ":::". */
        INVALID,
    }
}

/**
 * The reader's bookmarks, and the folders they are in, kept in one file, the same on iOS and Android. Every change is saved
 * before it counts: one that cannot be throws [EbException] and changes nothing, as does one that cannot be made. The Marks
 * folder ([MARKS_FOLDER]) is always there, and bookmarks found at the top when the file is opened go into it. May be used from any thread.
 */
class EbBookmarks private constructor(private var handle: Long) : AutoCloseable {
    private val lock = ReentrantReadWriteLock()

    companion object {
        /** The id of the Marks folder, which cannot be removed. */
        const val MARKS_FOLDER = "marks"

        /**
         * The bookmarks in [file], with a Marks folder named [marksFolderName] when it has none. A file that is not bookmarks is kept
         * beside its place (`<name>-unreadable.json`) and they start again. Throws [EbException] when the file is there but cannot be
         * read now: it is left as it is.
         */
        fun open(file: String, marksFolderName: String): EbBookmarks = EbBookmarks(EbNative.bookmarksOpen(file, marksFolderName))
    }

    private fun <T> call(body: (Long) -> T): T = lock.read {
        check(handle != 0L) { "the bookmarks are closed" }
        body(handle)
    }

    private fun ByteArray.json(): Any = JSONTokener(String(this, Charsets.UTF_8)).nextValue()

    private fun ByteArray.items(): List<EbBookmarkItem> =
        (json() as JSONArray).let { all -> (0 until all.length()).map { EbBookmarkItem.of(all.getJSONObject(it)) } }

    private fun ByteArray.outcome(): EbBookmarkItem {
        val outcome = json() as JSONObject
        outcome.text("refused")?.let { throw EbBookmarkRefused(EbBookmarkRefused.Reason.valueOf(it.uppercase(java.util.Locale.ROOT))) }
        return EbBookmarkItem.of(outcome.getJSONObject("item"))
    }

    override fun close() = lock.write {
        EbNative.bookmarksClose(handle)
        handle = 0
    }

    /** The file is a newer version's: there are no items, and nothing is saved over it. */
    val readOnly: Boolean = call { EbNative.bookmarksReadOnly(it) }.json() == true

    /** Every item, a folder's children in their order. */
    fun items(): List<EbBookmarkItem> = call { EbNative.bookmarksItems(it) }.items()

    fun item(id: String): EbBookmarkItem? = (call { EbNative.bookmarksItem(it, id) }.json() as? JSONObject)?.let { EbBookmarkItem.of(it) }

    /** What a folder holds (the top, for null), in order. */
    fun children(folder: String?): List<EbBookmarkItem> = call { EbNative.bookmarksChildren(it, folder) }.items()

    /** The folders from the top down to [folder], itself included. */
    fun path(folder: String?): List<EbBookmarkItem> = call { EbNative.bookmarksPath(it, folder) }.items()

    /** The verses of a chapter ([book] its OSIS id) that bookmarks mark, each once, in the colour of the first that marks it. */
    fun marks(book: String, chapter: Int): List<EbBookmarkMark> {
        val marks = call { EbNative.bookmarksMarks(it, book, chapter) }.json() as JSONArray
        return (0 until marks.length()).map { marks.getJSONObject(it) }.map { EbBookmarkMark(it.getInt("verse"), it.text("colour")) }
    }

    private fun add(type: String, name: String, folder: String?, detail: JSONObject.() -> Unit): EbBookmarkItem {
        val item = JSONObject().put("type", type).put("id", UUID.randomUUID().toString().uppercase(java.util.Locale.ROOT))
            .put("name", name).put("parent", folder).apply(detail)
        return call { EbNative.bookmarksAdd(it, item.toString()) }.outcome()
    }

    /** A new bookmark at the end of [folder] (the top, for null). Throws [EbBookmarkRefused] when the folder has that name. */
    fun addBookmark(reference: EbPlace, name: String, folder: String?): EbBookmarkItem =
        add("bookmark", name, folder) { put("reference", reference.json()) }

    /** A new folder at the end of [parent] (the top, for null). Throws [EbBookmarkRefused] when the name may not be used. */
    fun addFolder(name: String, colour: String?, parent: String?): EbBookmarkItem = add("folder", name, parent) { put("colour", colour) }

    private fun edit(id: String, changes: JSONObject): EbBookmarkItem =
        call { EbNative.bookmarksEdit(it, id, changes.toString()) }.outcome()

    /** A bookmark's new name and folder; one that changes folder goes to the end of it. Throws [EbBookmarkRefused]. */
    fun editBookmark(id: String, name: String, folder: String?): EbBookmarkItem =
        edit(id, JSONObject().put("name", name).put("parent", folder))

    /** A folder's new name and colour. Throws [EbBookmarkRefused]. */
    fun editFolder(id: String, name: String, colour: String?): EbBookmarkItem =
        edit(id, JSONObject().put("name", name).put("colour", colour))

    /** A bookmark was opened: its last-opened date is now. */
    fun opened(id: String) {
        call { EbNative.bookmarksOpened(it, id) }
    }

    /** Removes an item, and with a folder all it holds. False for the Marks folder, which stays. */
    fun remove(id: String): Boolean = call { EbNative.bookmarksRemove(it, id) }.json() == true

    /** Moves a child of [folder] from one place among its [children] to another. */
    fun move(folder: String?, from: Int, to: Int) {
        call { EbNative.bookmarksMove(it, folder, from, to) }
    }

    /** Takes [items] in place of all there are, for a screen that keeps the bookmarks itself. */
    fun replace(items: List<EbBookmarkItem>) {
        call { EbNative.bookmarksReplace(it, JSONArray(items.map { item -> item.json() }).toString()) }
    }
}
