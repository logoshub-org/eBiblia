// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

package org.logoshub.ebiblia

import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.file.Files
import java.util.zip.GZIPOutputStream
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/**
 * The apps' API (EbLibrary, EbInstallManager, EbVersification) on this computer's JVM, against the host build of the library
 * (tools/test_bindings.sh builds it) and ebsword's fixture modules (public domain, or our own) copied into a temporary library.
 */
class EbLibraryTest {
    // on the computer, the repository; on a device, the fixtures tools/run_android_tests.sh pushes
    private val repository = File(System.getProperty("ebiblia.repository") ?: "/data/local/tmp/ebiblia-test")
    private val fixtures = File(repository, "crates/ebsword/tests/fixtures")
    private lateinit var root: File
    private lateinit var library: EbLibrary

    @Before
    fun open() {
        EbVersification.locale = null
        root = Files.createTempDirectory("ebiblia-api").toFile()
        File(fixtures, "mods.d").copyRecursively(File(root, "library/mods.d"))
        File(fixtures, "modules").copyRecursively(File(root, "library/modules"))
        library = EbLibrary(File(root, "library").path, File(root, "usfm").path, File(root, "indexes").path)
    }

    @After
    fun close() {
        library.close()
        EbVersification.locale = null
        root.deleteRecursively()
    }

    @Test
    fun theModulesAndTheirFacts() {
        assertTrue("KJVZip" in library.moduleNames())
        val kjv = library.info("KJVZip")!!
        assertEquals(EbModuleKind.BIBLE, kjv.kind)
        assertEquals("Biblical Texts", kjv.type)
        assertEquals("KJV", kjv.versification)
        assertEquals("OSIS", kjv.sourceType)
        assertTrue(kjv.verseKeyed)
        assertFalse(kjv.encrypted)
        assertNull(library.info("Nope"))
        assertEquals("ZIP", library.configEntry("KJVZip", "CompressType"))
        assertNull(library.configEntry("KJVZip", "NoSuchKey"))
        assertTrue(library.modules(EbModuleKind.DICTIONARY).any { it.name == "DictZip" })
        assertFalse(library.hasFeature("KJVZip", "GreekDef"))
    }

    @Test
    fun chaptersByReferenceInTheLocale() {
        val chapter = library.readChapter("KJVZip", "John 3")!!
        assertEquals("John", chapter.osisBook)
        assertEquals(3, chapter.chapter)
        assertTrue(chapter.verses.first { it.first == 16 }.second.contains(">loved</w>"))
        assertEquals(chapter, library.chapter("KJVZip", "John", 3))
        assertNull(library.readChapter("KJVZip", "Nope 3"))
        assertNull(library.readChapter("DictZip", "John 3"))
        EbVersification.locale = "de"
        assertEquals(chapter, library.readChapter("KJVZip", "Johannes 3"))
        assertEquals("English names are read in any locale", chapter, library.readChapter("KJVZip", "John 3"))
    }

    @Test
    fun plainTextOfVerses() {
        val stripped = library.readStripped("KJVZip", "John 3:16")!!
        assertTrue(stripped, stripped.startsWith("For God so loved the world"))
        assertEquals(stripped, library.readStripped("KJVZip", "John.3.16"))
        assertNull(library.readStripped("Nope", "John 3:16"))
        val plain = library.readChapter("KJVZip", "John 3", plain = true)!!
        assertEquals(stripped, plain.verses.first { it.first == 16 }.second)
        assertFalse(plain.verses.any { it.second.contains("<") })
    }

    @Test
    fun dictionaries() {
        val keys = library.dictionaryKeys("DictZip")
        assertTrue(keys.isNotEmpty())
        val (key, text) = library.readEntry("DictZip", keys[0].lowercase())!!
        assertEquals(keys[0], key)
        assertTrue(text.isNotEmpty())
        assertNull(library.readEntry("KJVZip", "John 3:16"))
        assertTrue(library.dictionaryKeys("Nope").isEmpty())
    }

    @Test
    fun textsForTheReader() {
        // encoded text: its magic, and its text (UTF-16LE) holding the verse; ScriptureViewer's decoder reads the rest
        fun holds(data: ByteArray, words: String): Boolean = String(data, Charsets.UTF_16LE).contains(words) ||
            String(data.copyOfRange(1, data.size), Charsets.UTF_16LE).contains(words)
        val plain = library.text("KJVZip", "John", 3, EbTextOptions.NONE)!!
        assertEquals("EBTX", String(plain.copyOfRange(0, 4), Charsets.US_ASCII))
        assertTrue(holds(plain, "For God so loved the world"))
        val strongs = library.text("KJVZip", "John", 3, EbTextOptions.HEADINGS + EbTextOptions.STRONGS)!!
        assertFalse(strongs.contentEquals(plain))
        assertNull(library.text("KJVZip", "Gen", 51, EbTextOptions.NONE))
        assertNull(library.text("DictZip", "Gen", 1, EbTextOptions.NONE))
        assertNull(library.text("Nope", "Gen", 1, EbTextOptions.NONE))
        // by a reference, as the reader names a chapter or a verse
        assertTrue(library.text("KJVZip", "John 3", EbTextOptions.NONE)!!.contentEquals(plain))
        assertNull(library.text("KJVZip", "Nowhere 3", EbTextOptions.NONE))
        assertTrue(library.verseText("KJVZip", "John 3:16", EbTextOptions.NONE)!!
            .contentEquals(library.verseText("KJVZip", "John", 3, 16, EbTextOptions.NONE)!!))
        assertNull(library.commentaryText("KJVZip", "Nowhere 1", 1))

        val verse = library.verseText("KJVZip", "John", 3, 16, EbTextOptions.NONE)!!
        assertTrue(holds(verse, "For God so loved the world"))
        assertFalse(holds(verse, "Nicodemus"))
        val key = library.dictionaryKeys("DictZip").first()
        assertEquals("EBTX", String(library.entryText("DictZip", key)!!.copyOfRange(0, 4), Charsets.US_ASCII))
        assertNull(library.entryText("DictZip", "no such entry at all"))
        assertNull(library.commentaryText("KJVZip", "Nope", 1, 1))
        assertNull(library.usfmBible("KJVZip"))
    }

    @Test
    fun paratextVersifications() {
        assertEquals(listOf("Original", "Septuagint", "Vulgate", "English", "Russian Protestant", "Russian Orthodox"),
            EbVersification.paratextSystems.map { it.name })
        val english = EbVersification.paratextSystem("eng")!!
        assertEquals("English", english.name)
        assertEquals("Gen", english.books.first().osis)
        assertEquals(31, english.books.first().versesPerChapter.first())
        assertEquals(269, english.mappings.size)
        assertNull(english.source)
        assertNull(EbVersification.paratextSystem("KJV"))
    }

    @Test
    fun lockedModules() {
        assertTrue(library.info("KJVLocked")!!.encrypted)
        assertFalse("the fixture's conf has its key", library.info("KJVLocked")!!.locked)
        assertTrue(library.setCipherKey("KJVLocked", null))
        assertTrue(library.info("KJVLocked")!!.locked)
        assertNull(library.readChapter("KJVLocked", "Genesis 1"))
        assertEquals(listOf("KJVLocked"), library.adoptCipherKeys(mapOf("KJVLocked" to "TestKey-123", "KJVZip" to "x", "Nope" to "y")))
        assertFalse(library.info("KJVLocked")!!.locked)
        assertNotNull(library.readChapter("KJVLocked", "Genesis 1"))
        assertFalse("not enciphered", library.setCipherKey("KJVZip", "x"))
    }

    @Test
    fun theAboutPage() {
        val fields = library.about("KJVZip", currentVersion = "9.9")
        assertEquals("AboutModuleName", fields.first().title)
        assertEquals("KJVZip", fields.first().text)
        assertTrue(fields.any { it.title == "AboutModuleCurrentVersion" && it.text == "9.9" })
        assertTrue(library.about("Nope").isEmpty())
    }

    @Test
    fun theSearch() {
        assertFalse(library.hasSearchIndex("KJVZip"))
        assertNull(library.searchIndexSize("KJVZip"))
        assertNull("no index yet", library.search("KJVZip", "God"))
        assertEquals(Eb.ERR_CANCELLED, library.createSearchIndex("KJVZip", cancelled = { true }))
        val percents = mutableListOf<Int>()
        assertEquals(Eb.OK, library.createSearchIndex("KJVZip") { percents += it })
        assertEquals(100, percents.last())
        assertEquals(percents.sorted(), percents)
        assertTrue(library.hasSearchIndex("KJVZip"))
        assertTrue(library.searchIndexSize("KJVZip")!! > 1000)

        val found = library.search("KJVZip", "\"God so loved\"")!!
        assertEquals(listOf("John 3:16"), found.keys)
        assertEquals("John", found.hits.first().book)
        val inJohn = library.search("KJVZip", "God", EbSearchRange.BOOK, "John 3")!!
        assertTrue(inJohn.keys.isNotEmpty())
        assertTrue(inJohn.hits.all { it.book == "John" })
        assertFalse(library.search("KJVZip", "beginning", EbSearchRange.NEW_TESTAMENT)!!.hits.any { it.book == "Gen" })
        assertNull(library.search("KJVZip", "God", EbSearchRange.BOOK, "Nope"))

        EbVersification.locale = "de"
        assertEquals(listOf("Johannes 3:16"), library.search("KJVZip", "\"God so loved\"")!!.keys)
        EbVersification.locale = null

        assertEquals("God || so || loved", library.didYouMean("KJVZip", "God so lovedd"))
        assertTrue("loved" in library.suggestions("KJVZip", "lovedd").first().candidates)
        library.deleteSearchIndex("KJVZip")
        assertFalse(library.hasSearchIndex("KJVZip"))
    }

    @Test
    fun versificationAndReferences() {
        val books = EbVersification.books("KJV")
        assertEquals(66, books.size)
        assertEquals("Gen", books.first().osis)
        assertEquals(50, books.first().chapters)
        assertEquals("III John", books.first { it.osis == "3John" }.name)
        assertEquals("3 John", books.first { it.osis == "3John" }.displayName)
        assertTrue("NRSV" in EbVersification.systems)
        assertEquals(listOf("3 John 1:2"), EbVersification.verseReferences("III John 2", "KJV"))
        assertEquals(listOf("Genesis 4:25", "Genesis 4:26"), EbVersification.verseReferences("Gen 4:25-26"))
        assertEquals("en", EbVersification.locales.first().name)
        assertEquals("3 John 1:1", EbVersification.referenceString("III John 1:1"))
        // a book built as the apps build one, from ScriptureViewer's books
        assertEquals("Gen", EbVersificationBook("Genesis", "Gen", false, listOf(31)).abbreviation)

        assertEquals("de", EbVersification.chooseLocale(listOf("de-AT", "en")))
        assertEquals("de", EbVersification.locale)
        assertEquals("Genesis", EbVersification.englishBookName("1. Mose"))
        assertEquals("Nothing", EbVersification.englishBookName("Nothing"))
        assertEquals("1. Mose", EbVersification.books("KJV").first().name)
        assertEquals("en", EbVersification.chooseLocale(listOf("xx")))
        assertNull(EbVersification.locale)
    }

    // ---- Downloads, from a source served by a fetcher of Kotlin's

    private class MapFetcher(private val files: Map<String, ByteArray>) : EbFetcher {
        override fun fetch(url: String, call: EbFetchCall): Int {
            val body = files[url] ?: return 404
            if (!call.append(body)) return Eb.FETCH_CANCELLED
            call.progress(body.size.toLong(), body.size.toLong())
            return Eb.FETCH_OK
        }

        override fun size(url: String): Long = files[url]?.size?.toLong() ?: -1
    }

    /** A tar entry (POSIX ustar). */
    private fun tarEntry(name: String, body: ByteArray): ByteArray {
        val header = ByteArray(512)
        fun put(text: String, at: Int) = text.toByteArray().copyInto(header, at)
        put(name, 0)
        put("0000644", 100)
        put("0000000", 108)
        put("0000000", 116)
        put("%011o".format(body.size), 124)
        put("%011o".format(1_764_000_000), 136)
        put("        ", 148)
        put("0", 156)
        put("ustar", 257)
        put("00", 263)
        put("%06o".format(header.sumOf { it.toInt() and 0xff }), 148)
        header[154] = 0
        return header + body + ByteArray((512 - body.size % 512) % 512)
    }

    /** The source `https://example.org/sword/`: the fixtures' confs as mods.d.tar.gz, and KJVZip's files with a listing of them
     *  (no package, so they are fetched one by one). */
    private fun source(): Map<String, ByteArray> {
        val tar = ByteArrayOutputStream()
        for (conf in File(fixtures, "mods.d").listFiles()!!.filter { it.name.endsWith(".conf") }.sortedBy { it.name }) {
            tar.write(tarEntry("mods.d/${conf.name}", conf.readBytes()))
        }
        tar.write(ByteArray(1024))
        val gz = ByteArrayOutputStream()
        GZIPOutputStream(gz).use { it.write(tar.toByteArray()) }
        val files = mutableMapOf("https://example.org/sword/mods.d.tar.gz" to gz.toByteArray())
        val listing = StringBuilder("<html><body><pre>")
        for (file in File(fixtures, "modules/texts/kjvzip").listFiles()!!.sortedBy { it.name }) {
            files["https://example.org/sword/modules/texts/kjvzip/${file.name}"] = file.readBytes()
            listing.append("<a href=\"${file.name}\">${file.name}</a>  02-Dec-2026 10:00  ${file.length()}\n")
        }
        files["https://example.org/sword/modules/texts/kjvzip/"] = listing.append("</pre></body></html>").toString().toByteArray()
        return files
    }

    @Test
    fun downloadsFromASource() {
        val statuses = mutableListOf<Pair<Long, Long>>()
        val installer = EbInstallManager.open(File(root, "installer").path, MapFetcher(source())) { _, total, done -> statuses += total to done }!!
        val target = File(root, "empty").apply { File(this, "mods.d").mkdirs() }.let { EbLibrary(it.path) }
        try {
            assertTrue("the default sources", installer.sources().isNotEmpty())
            val source = EbSource("Test", "HTTPS", "example.org", "/sword/", "test", false)
            assertTrue(installer.add(source))
            assertFalse(installer.add(source))
            assertEquals("example.org", installer.sources().first { it.caption == "Test" }.host)

            assertEquals("nothing fetched before the disclaimer", EbInstallManager.REFUSED, installer.refresh("Test"))
            installer.confirmDisclaimer()
            assertEquals(0, installer.refresh("Test"))
            assertEquals(statuses.last().first, statuses.last().second)

            val kjv = installer.modules("Test", target).first { it.name == "KJVZip" }
            assertEquals(EbRemoteModule.Status.NEW, kjv.status)
            assertEquals(EbModuleKind.BIBLE, kjv.info?.kind)
            assertEquals(null, kjv.info?.category)
            assertEquals("Biblical Texts", kjv.category) // with no Category, the type, as SWORD gave it
            assertEquals(EbRemoteModule.Status.SAME, installer.modules("Test", library).first { it.name == "KJVZip" }.status)

            val facts = installer.withRemoteModule("KJVZip", "Test", target) { Triple(it.configEntry("SourceType"), it.configEntry("CompressType"), it.locked) }
            assertEquals(Triple("OSIS", "ZIP", false), facts)
            assertNull(installer.withRemoteModule("Nope", "Test") { it.info })
            assertEquals("KJVZip", installer.about("KJVZip", "Test").first().text)

            assertEquals(0, installer.install("KJVZip", "Test", target))
            assertTrue(target.readStripped("KJVZip", "John 3:16")!!.startsWith("For God so loved"))
            assertEquals(EbRemoteModule.Status.SAME, installer.modules("Test", target).first { it.name == "KJVZip" }.status)
            assertNotEquals(0, installer.install("Nope", "Test", target))
            assertEquals(0, installer.uninstall("KJVZip", target))
            assertNull(target.info("KJVZip"))

            assertTrue(installer.remove("Test"))
            assertFalse(installer.remove("Test"))
            assertEquals("SWORD's code for a source it does not have", -10, installer.refresh("Missing"))
            assertTrue(EbInstallManager.usfmRepositories().isNotEmpty())
        } finally {
            target.close()
            installer.close()
        }
    }
}
