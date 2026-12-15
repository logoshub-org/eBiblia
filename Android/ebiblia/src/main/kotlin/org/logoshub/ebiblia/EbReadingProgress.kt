// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

import java.util.GregorianCalendar
import java.util.Locale
import java.util.TimeZone
import java.util.concurrent.locks.ReentrantReadWriteLock
import kotlin.concurrent.read
import kotlin.concurrent.write
import org.json.JSONArray
import org.json.JSONTokener

/** A day of the Gregorian calendar, with its year: each year is read afresh. */
data class EbDay(val year: Int, val month: Int, val day: Int) : Comparable<EbDay> {
    /** "2026-11-10". */
    val key: String get() = String.format(Locale.ROOT, "%04d-%02d-%02d", year, month, day)

    /** "11.10": how a devotional keys its entry for the day. */
    val entryKey: String get() = String.format(Locale.ROOT, "%02d.%02d", month, day)

    override fun compareTo(other: EbDay): Int = compareValuesBy(this, other, EbDay::year, EbDay::month, EbDay::day)

    companion object {
        /** The day [timeMillis] falls on in [timeZone], in the Gregorian calendar. */
        fun of(timeMillis: Long, timeZone: TimeZone = TimeZone.getDefault()): EbDay {
            val calendar = GregorianCalendar(timeZone, Locale.ROOT).apply {
                gregorianChange = java.util.Date(Long.MIN_VALUE) // Gregorian throughout, as the file's days are
                this.timeInMillis = timeMillis
            }
            return EbDay(calendar.get(GregorianCalendar.YEAR), calendar.get(GregorianCalendar.MONTH) + 1,
                calendar.get(GregorianCalendar.DAY_OF_MONTH))
        }

        /** "2026-11-10" read; null when it is not one. */
        fun of(key: String): EbDay? {
            val parts = key.split('-')
            if (key.length != 10 || parts.size != 3) return null
            return EbDay(parts[0].toIntOrNull() ?: return null, parts[1].toIntOrNull() ?: return null, parts[2].toIntOrNull() ?: return null)
        }
    }
}

/**
 * The days of a devotional or reading plan the reader has read, for each work by its name, kept in one file, the same on iOS
 * and Android. Every change is saved before it counts: one that cannot be throws [EbException] and changes nothing. May be
 * used from any thread.
 */
class EbReadingProgress private constructor(private var handle: Long) : AutoCloseable {
    private val lock = ReentrantReadWriteLock()

    companion object {
        /**
         * The reading progress in [file] (PocketSword's `EBReadingProgress.json`); none there, none are read. A file that is not
         * reading progress is kept beside its place (`<name>-unreadable.json`) and they start again. Throws [EbException] when the file
         * is there but cannot be read now: it is left as it is.
         */
        fun open(file: String): EbReadingProgress = EbReadingProgress(EbNative.readingProgressOpen(file))
    }

    private fun <T> call(body: (Long) -> T): T = lock.read {
        check(handle != 0L) { "the reading progress is closed" }
        body(handle)
    }

    private fun ByteArray.json(): Any = JSONTokener(String(this, Charsets.UTF_8)).nextValue()

    override fun close() = lock.write {
        EbNative.readingProgressClose(handle)
        handle = 0
    }

    /** The file is a newer version's: no day is read, and nothing is saved over it. */
    val readOnly: Boolean = call { EbNative.readingProgressReadOnly(it) }.json() == true

    fun isRead(day: EbDay, module: String): Boolean = call { EbNative.readingProgressIsRead(it, module, day.key) }.json() == true

    /** The days of [module] read, in order. */
    fun days(module: String): List<EbDay> {
        val all = call { EbNative.readingProgressDays(it, module) }.json() as JSONArray
        return (0 until all.length()).mapNotNull { EbDay.of(all.getString(it)) }
    }

    fun count(module: String): Int = (call { EbNative.readingProgressCount(it, module) }.json() as Number).toInt()

    /**
     * Marks [day] of [module] read or not. True when that changed it; a day already so is not saved again. Throws
     * [EbException] (argument) for a day that is not one.
     */
    fun setRead(read: Boolean, day: EbDay, module: String): Boolean =
        call { EbNative.readingProgressSet(it, module, day.key, if (read) 1 else 0) }.json() == true

    /** Forgets every day read of [module], so that it can be read again from the start. True when there were any. */
    fun clear(module: String): Boolean = call { EbNative.readingProgressClear(it, module) }.json() == true
}
