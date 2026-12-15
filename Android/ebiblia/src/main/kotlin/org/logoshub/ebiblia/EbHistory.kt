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

/** One place in the history. */
data class EbHistoryEntry(
    val reference: EbPlace,
    /** The work it was read in, by its name; null in an entry kept without one. */
    val module: String?,
    /** When it was read, in seconds since 1970; null when it is not known. */
    val date: Long?,
) {
    internal companion object {
        fun of(o: JSONObject) = EbHistoryEntry(EbPlace.of(o.getJSONObject("reference")), o.text("module"),
            if (o.isNull("date")) null else o.getLong("date"))
    }
}

/**
 * The places the reader has read, most recent first, at most [MAX_ENTRIES], kept in one file, the same on iOS and Android.
 * Every change is saved before it counts: one that cannot be throws [EbException] and changes nothing. May be used from any
 * thread.
 */
class EbHistory private constructor(private var handle: Long) : AutoCloseable {
    private val lock = ReentrantReadWriteLock()

    companion object {
        /** The most places the history keeps. */
        const val MAX_ENTRIES = 100

        /**
         * The history in [file]; none there, it is empty. A file that is not a history is kept beside its place
         * (`<name>-unreadable.json`) and it starts again. Throws [EbException] when the file is there but cannot be read now: it
         * is left as it is.
         */
        fun open(file: String): EbHistory = EbHistory(EbNative.historyOpen(file))
    }

    private fun <T> call(body: (Long) -> T): T = lock.read {
        check(handle != 0L) { "the history is closed" }
        body(handle)
    }

    override fun close() = lock.write {
        EbNative.historyClose(handle)
        handle = 0
    }

    /** The file is a newer version's: there are no entries, and nothing is saved over it. */
    val readOnly: Boolean = call { EbNative.historyReadOnly(it) }.let { JSONTokener(String(it, Charsets.UTF_8)).nextValue() } == true

    /** Most recent first. */
    fun entries(): List<EbHistoryEntry> {
        val all = JSONArray(String(call { EbNative.historyEntries(it) }, Charsets.UTF_8))
        return (0 until all.length()).map { EbHistoryEntry.of(all.getJSONObject(it)) }
    }

    /**
     * The reader is at [reference] in [module], now: it goes to the top. The same place in the same work moves up and is not
     * repeated (an entry without a work is the place in any); past [MAX_ENTRIES], the oldest goes.
     */
    fun add(reference: EbPlace, module: String?) {
        call { EbNative.historyAdd(it, reference.json().toString(), module) }
    }

    /** Removes the entry at [index] (0 the most recent). */
    fun remove(index: Int) {
        call { EbNative.historyRemove(it, index) }
    }

    fun clear() {
        call { EbNative.historyClear(it) }
    }
}
