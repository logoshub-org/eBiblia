// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

import java.io.File
import java.nio.file.Files
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test

/**
 * The JNI glue on this computer's JVM, against the host build of the library (tools/test_bindings.sh builds it) and
 * ebsword's fixture modules (public domain, or our own) copied into a temporary library.
 */
class EbNativeTest {
    // on the computer, the repository; on a device, the fixtures tools/run_android_tests.sh pushes
    private val repository = File(System.getProperty("ebiblia.repository") ?: "/data/local/tmp/ebiblia-test")
    private lateinit var root: File
    private var library = 0L

    @Before
    fun open() {
        root = Files.createTempDirectory("ebiblia-kotlin").toFile()
        val fixtures = File(repository, "crates/ebsword/tests/fixtures")
        File(fixtures, "mods.d").copyRecursively(File(root, "library/mods.d"))
        File(fixtures, "modules").copyRecursively(File(root, "library/modules"))
        library = EbNative.libraryOpen(File(root, "library").path, File(root, "usfm").path, File(root, "indexes").path)
        assertNotEquals(0L, library)
    }

    @After
    fun close() {
        EbNative.libraryClose(library)
        root.deleteRecursively()
    }

    private fun ByteArray.text() = String(this, Charsets.UTF_8)
    private fun ByteArray.array() = JSONArray(text())
    private fun ByteArray.obj() = JSONObject(text())

    private fun failure(status: Int, body: () -> Unit): JSONObject {
        try {
            body()
        } catch (e: EbException) {
            assertEquals(status, e.status)
            return JSONObject(String(e.json, Charsets.UTF_8))
        }
        fail("no EbException")
        throw AssertionError()
    }

    /** The text's rules over a text's bytes: each native reaches its C call, and bad bytes throw. */
    @Test
    fun theTextsRules() {
        val chapter = EbNative.libraryText(library, "KJVZip", "John", 3, Eb.OPTION_HEADINGS or Eb.OPTION_FOOTNOTES)
        val json = EbNative.textJson(chapter).obj()
        assertTrue(json.getString("text").contains("For God so loved the world"))
        val verse16 = json.getJSONArray("verses").let { verses ->
            (0 until verses.length()).map { verses.getJSONObject(it) }.first { it.getInt("verse") == 16 }
        }

        // a tap on verse 16's number, a tap past the end, and the verse copied
        val tapped = EbNative.textTap(chapter, verse16.getInt("start")).obj()
        assertEquals("verse", tapped.getString("kind"))
        assertEquals(16, tapped.getJSONObject("context").getInt("verse"))
        assertEquals("John", tapped.getJSONObject("context").getJSONObject("passage").getString("book"))
        assertEquals("null", EbNative.textTap(chapter, Int.MAX_VALUE).text())
        assertEquals("null", EbNative.textTap(chapter, -1).text())
        val copied = EbNative.textCopiedVerse(chapter, 16).obj()
        assertTrue(copied.getString("text"), copied.getString("text").startsWith("16 For God so loved"))
        assertEquals(16, copied.getJSONObject("verses").getInt("first"))
        assertEquals(copied.toString(), EbNative.textCopied(chapter, verse16.getLong("start"), verse16.getLong("length")).obj().toString())

        // highlights, blocks with the classic sheet given and not, problems
        val painted = EbNative.textHighlights(chapter, """[{"verse": 16, "style": {"name": "bookmark", "colour": "#FF0000"}}]""").array()
        assertEquals(verse16.getInt("start"), painted.getJSONObject(0).getInt("start"))
        val sheet = EbNative.styleSheetClassic().text()
        assertTrue(JSONObject(sheet).getJSONObject("blocks").has("s1"))
        assertEquals(EbNative.textBlocks(chapter, null).text(), EbNative.textBlocks(chapter, sheet).text())
        assertEquals(0, EbNative.textProblems(chapter).array().length())

        // texts made: from JSON, with a heading, and two sections as one (one untitled)
        val provided = EbNative.textFromJson("""{"text": "Hello world"}""")
        assertEquals("Hello world", EbNative.textJson(provided).obj().getString("text"))
        val headed = EbNative.textPrependingHeading(provided, "Greeting", "s1")
        assertEquals("Greeting\nHello world", EbNative.textJson(headed).obj().getString("text"))
        val combined = EbNative.textCombined(arrayOf("First", null), arrayOf(provided, headed))
        assertEquals("First\nHello world\n\nGreeting\nHello world", EbNative.textJson(combined).obj().getString("text"))

        failure(Eb.ERR_ARGUMENT) { EbNative.textProblems(ByteArray(3)) }
        failure(Eb.ERR_ARGUMENT) { EbNative.textFromJson("[1]") }
        failure(Eb.ERR_ARGUMENT) { EbNative.textPrependingHeading(provided, "x", "no-such-role") }
        failure(Eb.ERR_ARGUMENT) { EbNative.textCombined(arrayOf("one"), arrayOf()) }
    }

    @Test
    fun modulesAndReading() {
        assertTrue(EbNative.version().isNotEmpty())
        val names = EbNative.libraryModules(library).array().let { a -> (0 until a.length()).map { a.getJSONObject(it).getString("name") } }
        assertTrue("KJVZip" in names && "DictZip" in names)
        assertEquals("bible", EbNative.libraryModule(library, "KJVZip").obj().getString("kind"))
        val chapter = EbTable(EbNative.libraryChapter(library, "KJVZip", "John", 3))
        assertEquals(Eb.CHAPTER_COLUMNS, chapter.columns)
        val sixteen = (0 until chapter.rows).first { chapter.cell(it, Eb.CHAPTER_VERSE) == 16 }
        assertTrue(chapter.string(sixteen, Eb.CHAPTER_TEXT).contains(">loved</w>"))
        assertEquals(0, chapter.cell(sixteen, Eb.CHAPTER_LINKED))
        val texts = EbTable(EbNative.libraryVerseTexts(library, "KJVZip", "John", 3))
        assertTrue((0 until texts.rows).any { texts.string(it, Eb.VERSE_TEXT).startsWith("For God so loved") })
        assertEquals("ZIP", EbNative.libraryConfigEntry(library, "KJVZip", "CompressType").text().trim('"'))
        val keys = EbTable(EbNative.libraryKeys(library, "DictZip", null))
        assertTrue(keys.rows > 0)
        val entry = EbNative.libraryEntry(library, "DictZip", keys.string(0, Eb.KEY_TEXT)).obj()
        assertEquals(keys.string(0, Eb.KEY_TEXT), entry.getString("key"))
    }

    @Test
    fun failuresAreThrown() {
        val missing = failure(Eb.ERR_NOT_FOUND) { EbNative.libraryModule(library, "Nope") }
        assertEquals("notFound", missing.getString("error"))
        failure(Eb.ERR_UNSUPPORTED) { EbNative.libraryChapter(library, "DictZip", "Gen", 1) }
        // a locked module, then its key
        EbNative.librarySetCipherKey(library, "KJVLocked", null)
        failure(Eb.ERR_LOCKED) { EbNative.libraryChapter(library, "KJVLocked", "Gen", 1) }
        EbNative.librarySetCipherKey(library, "KJVLocked", "TestKey-123")
        EbNative.libraryChapter(library, "KJVLocked", "Gen", 1)
        failure(Eb.ERR_ARGUMENT) { EbNative.libraryModule(library, "a\u0000b") }
        failure(Eb.ERR_NO_INDEX) { EbNative.librarySearch(library, "KJVZip", "God", 0, Eb.RANGE_ALL, null, null) }
    }

    @Test
    fun charactersBeyondTheBasicPlaneCrossBothWays() {
        // UTF-16 in, UTF-8 out: a character JNI's modified UTF-8 would have split into two
        val name = "Mod𝔊א"
        val missing = failure(Eb.ERR_NOT_FOUND) { EbNative.libraryModule(library, name) }
        assertEquals("no module $name", missing.getString("message"))
        assertTrue(EbNative.reference("1. Mose", "de").text().contains("\"englishName\":\"Genesis\""))
        val verse = EbNative.verses("1Mo 1:1", null, "de").array().getJSONObject(0)
        assertEquals("1. Mose 1:1", verse.getString("text"))
    }

    @Test
    fun searchWithProgressAndCancelling() {
        val stop = object : EbProgress {
            override fun cancelled() = true
        }
        failure(Eb.ERR_CANCELLED) { EbNative.libraryBuildIndex(library, "KJVZip", stop) }
        val throws = object : EbProgress {
            override fun cancelled(): Boolean = throw IllegalStateException("from Kotlin")
        }
        failure(Eb.ERR_CANCELLED) { EbNative.libraryBuildIndex(library, "KJVZip", throws) }
        val seen = mutableListOf<Pair<Long, Long>>()
        val progress = object : EbProgress {
            override fun report(done: Long, total: Long) {
                seen += done to total
            }
        }
        EbNative.libraryBuildIndex(library, "KJVZip", progress)
        assertTrue(seen.isNotEmpty() && seen.last().first == seen.last().second)
        assertEquals("true", EbNative.libraryHasIndex(library, "KJVZip").text())
        val hits = EbTable(EbNative.librarySearch(library, "KJVZip", "\"God so loved\"", 0, Eb.RANGE_ALL, null, null))
        assertEquals(1, hits.rows)
        assertEquals("John", hits.string(0, Eb.HIT_BOOK))
        assertEquals(3, hits.cell(0, Eb.HIT_CHAPTER))
        assertEquals(16, hits.cell(0, Eb.HIT_VERSE))
        assertEquals("\"God so loved\"", EbNative.libraryDidYouMean(library, "KJVZip", "God so lovedd", 0).text())
    }

    /** A fetcher of Kotlin's: a map of URLs to bodies, given in two pieces. */
    private class MapFetcher(private val files: Map<String, ByteArray>) : EbFetcher {
        val asked = mutableListOf<String>()
        override fun fetch(url: String, call: EbFetchCall): Int {
            asked += url
            if (url.contains("throws")) throw java.io.IOException("the network is down")
            val body = files[url] ?: return 404
            val half = body.size / 2
            if (!call.append(body.copyOfRange(0, half))) return Eb.FETCH_CANCELLED
            call.progress(half.toLong(), body.size.toLong())
            if (!call.append(body.copyOfRange(half, body.size))) return Eb.FETCH_CANCELLED
            call.progress(body.size.toLong(), body.size.toLong())
            return Eb.FETCH_OK
        }

        override fun size(url: String): Long = files[url]?.size?.toLong() ?: -1
    }

    @Test
    fun downloadsThroughAKotlinFetcher() {
        val catalogue = """
            languageCode,translationId,languageName,languageNameInEnglish,title,description,Redistributable,Copyright,UpdateDate,OTbooks,NTbooks,DCbooks,textDirection,downloadable,shortTitle
            eng,eng-sample,English,English,Sample Bible,The sample,True,public domain,2026-12-02,2,1,0,ltr,True,SAMPLE
        """.trimIndent().toByteArray()
        val fetcher = MapFetcher(mapOf(
            "https://example.org/translations.csv" to catalogue,
            "https://example.org/eng-sample_usfm.zip" to ByteArray(1234)))
        val installer = EbNative.installerOpen(File(root, "installer").path, null, fetcher)
        try {
            fun repository(catalogueUrl: String) = JSONObject(mapOf(
                "id" to "test", "caption" to "Test", "format" to "usfm", "catalogue" to catalogueUrl,
                "download" to "https://example.org/{id}_usfm.zip")).toString()
            val seen = mutableListOf<Long>()
            val languages = EbNative.installerUsfmCatalogue(installer, repository("https://example.org/translations.csv"), true, null).array()
            assertEquals("eng-sample", languages.getJSONObject(0).getJSONArray("bibles").getJSONObject(0).getString("id"))
            val repository = repository("https://example.org/translations.csv")
            assertEquals("1234", EbNative.installerUsfmSize(installer, repository, "eng-sample").text())
            assertEquals("null", EbNative.installerUsfmSize(installer, repository, "eng-none").text())
            val notFound = failure(Eb.ERR_FETCH) {
                EbNative.installerUsfmCatalogue(installer, repository("https://example.org/none.csv"), true, null)
            }
            assertEquals(404, notFound.getInt("httpStatus"))
            val threw = failure(Eb.ERR_FETCH) {
                EbNative.installerUsfmCatalogue(installer, repository("https://example.org/throws.csv"), true, null)
            }
            assertTrue(threw.getString("message"), threw.getString("message").contains("the network is down"))
            val stop = object : EbProgress {
                override fun report(done: Long, total: Long) { seen += done }
                override fun cancelled() = true
            }
            failure(Eb.ERR_CANCELLED) {
                EbNative.installerUsfmCatalogue(installer, repository("https://example.org/translations.csv"), true, stop)
            }
            assertFalse(fetcher.asked.isEmpty())
        } finally {
            EbNative.installerClose(installer)
        }
    }
}
