// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

import java.io.File
import java.nio.file.Files
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** The bookmarks' API over the library. The file's own rules are tested in `crates/ebuserdata`. */
class EbBookmarksTest {
    private lateinit var folder: File
    private val file get() = File(folder, "EBBookmarks.json")

    @Before
    fun open() {
        folder = Files.createTempDirectory("ebiblia-bookmarks").toFile()
    }

    @After
    fun close() {
        folder.deleteRecursively()
    }

    private fun bookmarks() = EbBookmarks.open(file.path, "Marks")

    private fun refused(reason: EbBookmarkRefused.Reason, body: () -> Unit) =
        assertEquals(reason, assertThrows(EbBookmarkRefused::class.java, body).reason)

    @Test
    fun bookmarksAreAddedChangedAndKept() {
        val bookmarks = bookmarks()
        assertFalse(bookmarks.readOnly)
        assertEquals(listOf(EbBookmarks.MARKS_FOLDER), bookmarks.items().map { it.id })
        val psalms = bookmarks.addFolder("Psalms 詩篇 😀", "#00FF00", null)
        assertTrue(psalms.isFolder)
        val place = EbPlace("Ps", 23, 1, 3)
        val shepherd = bookmarks.addBookmark(place, "Shepherd", psalms.id)
        assertFalse(shepherd.isFolder)
        assertEquals(place, shepherd.reference)
        assertEquals(psalms.id, shepherd.parent)
        refused(EbBookmarkRefused.Reason.DUPLICATE) { bookmarks.addBookmark(place, "Shepherd", psalms.id) }
        refused(EbBookmarkRefused.Reason.INVALID) { bookmarks.addFolder("a:::b", null, null) }
        assertEquals(listOf(1, 2, 3).map { EbBookmarkMark(it, "#00FF00") }, bookmarks.marks("Ps", 23))
        assertEquals(listOf(psalms), bookmarks.path(psalms.id))

        val moved = bookmarks.editBookmark(shepherd.id, "The Lord", EbBookmarks.MARKS_FOLDER)
        assertEquals(EbBookmarks.MARKS_FOLDER, moved.parent)
        assertEquals("Psalms", bookmarks.editFolder(psalms.id, "Psalms", null).name)
        bookmarks.opened(shepherd.id)
        bookmarks.move(null, 1, 0)
        val all = bookmarks.items()
        assertEquals(listOf("Psalms", "Marks"), bookmarks.children(null).map { it.name })
        bookmarks.close()

        val again = bookmarks()
        assertEquals(all, again.items())
        val written = file.readText()
        again.replace(all)
        assertEquals("given back whole, the file is the same", written, file.readText())
        assertTrue(again.remove(psalms.id))
        assertNull(again.item(psalms.id))
        assertFalse("the Marks folder stays", again.remove(EbBookmarks.MARKS_FOLDER))
        assertEquals(Eb.ERR_NOT_FOUND, assertThrows(EbException::class.java) { again.remove(psalms.id) }.status)
        again.close()
    }

    @Test
    fun aNewerVersionsFileIsLeftAsItIs() {
        val newer = "{\"version\": 9, \"items\": []}"
        file.writeText(newer)
        bookmarks().use { bookmarks ->
            assertTrue(bookmarks.readOnly)
            assertEquals(Eb.ERR_UNSUPPORTED, assertThrows(EbException::class.java) { bookmarks.addFolder("a", null, null) }.status)
        }
        assertEquals(newer, file.readText())
    }

    @Test
    fun aFileThatCannotBeReadNowIsAnError() {
        file.mkdir() // there, and not a file that can be read
        assertEquals(Eb.ERR_IO, assertThrows(EbException::class.java) { bookmarks() }.status)
    }
}
