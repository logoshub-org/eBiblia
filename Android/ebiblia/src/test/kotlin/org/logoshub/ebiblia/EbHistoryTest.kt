// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

import java.io.File
import java.nio.file.Files
import java.util.TimeZone
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** The history's and the reading progress's API over the library. The files' own rules are tested in `crates/ebuserdata`. */
class EbHistoryTest {
    private lateinit var folder: File

    @Before
    fun open() {
        folder = Files.createTempDirectory("ebiblia-history").toFile()
    }

    @After
    fun close() {
        folder.deleteRecursively()
    }

    private fun fails(status: Int, body: () -> Unit) = assertEquals(status, assertThrows(EbException::class.java, body).status)

    @Test
    fun aPlaceReadGoesToTheTopAndIsKept() {
        val file = File(folder, "EBHistory.json").path
        val john = EbPlace("John", 3, 16)
        EbHistory.open(file).use { history ->
            assertFalse(history.readOnly)
            assertTrue(history.entries().isEmpty())
            history.add(john, "KJV")
            history.add(EbPlace("Gen", 1, 1), null)
            history.add(john, "KJV")
            assertEquals(listOf("John", "Gen"), history.entries().map { it.reference.book })
            assertEquals("KJV", history.entries()[0].module)
            assertTrue(Math.abs(history.entries()[0].date!! - System.currentTimeMillis() / 1000) < 5)
            assertNull(history.entries()[1].module)
            fails(Eb.ERR_ARGUMENT) { history.add(EbPlace("John", 0, 1), null) }
            history.remove(1)
            fails(Eb.ERR_ARGUMENT) { history.remove(1) }
        }
        EbHistory.open(file).use { history ->
            assertEquals(listOf(john), history.entries().map { it.reference })
            assertEquals(listOf("KJV"), history.entries().map { it.module })
            history.clear()
        }
        EbHistory.open(file).use { assertTrue(it.entries().isEmpty()) }
    }

    @Test
    fun aNewerVersionsHistoryIsLeftAsItIs() {
        val file = File(folder, "EBHistory.json")
        val newer = """{"version": 9, "entries": []}"""
        file.writeText(newer)
        EbHistory.open(file.path).use { history ->
            assertTrue(history.readOnly)
            fails(Eb.ERR_UNSUPPORTED) { history.clear() }
        }
        assertEquals(newer, file.readText())
    }

    @Test
    fun aDayIsGregorianAndKeyedAsTheFileAndTheDevotionalsKeyIt() {
        val lateOnTheThird = 1_770_159_600_000L // 2026-02-03T23:00:00Z
        assertEquals(EbDay(2026, 2, 3), EbDay.of(lateOnTheThird, TimeZone.getTimeZone("UTC")))
        assertEquals(4, EbDay.of(lateOnTheThird, TimeZone.getTimeZone("Australia/Sydney")).day)
        assertEquals("0999-01-09", EbDay(999, 1, 9).key)
        assertEquals("02.03", EbDay(2026, 2, 3).entryKey)
        assertEquals(EbDay(2026, 11, 10), EbDay.of("2026-11-10"))
        assertNull(EbDay.of("2026-11-1"))
        assertNull(EbDay.of("today"))
    }

    @Test
    fun theReadingProgressAreMarkedAndKept() {
        val file = File(folder, "EBReadingProgress.json").path
        val day = EbDay(2026, 11, 10)
        val next = EbDay(2026, 11, 11)
        EbReadingProgress.open(file).use { days ->
            assertFalse(days.readOnly)
            assertTrue(days.setRead(true, next, "MCheyne"))
            assertTrue(days.setRead(true, day, "MCheyne"))
            assertFalse("already read", days.setRead(true, day, "MCheyne"))
            assertTrue(days.setRead(true, day, "Daily"))
            assertTrue(days.isRead(day, "MCheyne"))
            assertFalse("each year afresh", days.isRead(EbDay(2027, 11, 10), "MCheyne"))
            assertEquals(listOf(day, next), days.days("MCheyne"))
            assertEquals(2, days.count("MCheyne"))
            fails(Eb.ERR_ARGUMENT) { days.setRead(true, EbDay(2026, 2, 30), "M") }
        }
        EbReadingProgress.open(file).use { days ->
            assertEquals(2, days.count("MCheyne"))
            assertTrue(days.clear("MCheyne"))
            assertFalse(days.clear("MCheyne"))
            assertEquals("another work keeps its days", 1, days.count("Daily"))
        }
    }
}
