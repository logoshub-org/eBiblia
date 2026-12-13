// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

package org.logoshub.ebiblia

import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.file.Files
import java.util.Locale
import java.util.zip.GZIPOutputStream
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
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
        assertEquals(emptyList<EbModuleInfo>(), library.modulesWithFeature("GreekDef"))
        assertEquals("en", kjv.language)
        assertFalse(kjv.readingPlan)
        assertNull(kjv.installSize)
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
        val passage = library.passage("KJVZip", "John.3.16 John.3.17")!!
        assertEquals(listOf("John 3:16", "John 3:17"), passage.map { it.verse.text })
        assertEquals("John.3.16", passage[0].verse.osis)
        assertTrue(passage[0].text, passage[0].text.startsWith("For God so loved the world"))
        assertTrue(passage[1].text, passage[1].text.startsWith("For God sent not his Son"))
        assertEquals(passage, library.passage("KJVZip", "Jn 3:16-17"))
        assertEquals(passage, library.passage("KJVZip", "3:16-17", from = "John 1"))
        assertEquals(emptyList<EbPassageVerse>(), library.passage("KJVZip", "3:16-17"))
        assertEquals(listOf(1, 2), library.passage("KJVZip", "John 3", limit = 2)!!.map { it.verse.verse })
        assertNull(library.passage("Nope", "John 3:16"))
        assertNull(library.passage("DictZip", "John 3:16"))
        val plain = library.readChapter("KJVZip", "John 3", plain = true)!!
        assertEquals(passage[0].text, plain.verses.first { it.first == 16 }.second)
        assertFalse(plain.verses.any { it.second.contains("<") })
    }

    @Test
    fun dictionaries() {
        val keys = library.dictionaryKeys("DictZip")
        assertTrue("shown as a word", "Love" in keys)
        assertTrue("a number as it is", "G0026" in keys)
        assertEquals(listOf("Love"), library.dictionaryKeys("DictZip", matching = "lov"))
        val (key, text) = library.readEntry("DictZip", "Love")!!
        assertEquals("as the module writes it", "LOVE", key)
        assertTrue(text.isNotEmpty())
        assertNull(library.readEntry("KJVZip", "John 3:16"))
        assertTrue(library.dictionaryKeys("Nope").isEmpty())
    }

    @Test
    fun lexicons() {
        assertNotNull(library.keyMeaning("DictZip", "G0026"))
        assertNull(library.keyMeaning("DictZip", "Love"))
        // the fixture's dictionary declares no lexicon's feature: it is looked in when the app prefers it
        assertEquals(EbLexiconEntry("G26", "GreekDef", emptyList(), null, null), library.lexicon("strong:G26"))
        assertEquals(EbLexiconEntry("G26", "GreekDef", listOf("DictZip"), "DictZip", "G0026"),
            library.lexicon("strong:G26", preferred = listOf("Nope", "DictZip")))
        assertNotNull(library.entryText("DictZip", "G0026"))
        assertNull(library.lexicon("strongMorph:TH8799")!!.feature)
        assertNull(library.lexicon(""))
    }

    @Test
    fun chaptersAReferenceNames() {
        EbVersification.locale = "de"
        assertEquals(listOf("1. Mose 49", "1. Mose 50", "2. Mose 1"),
            library.chapters("KJVZip", "Genesis 49-50; 2. Mose 1:3").map { it.text })
        assertTrue(library.chapters("DictZip", "Genesis 1").isEmpty())
        assertEquals("an entry that names none", emptyList<EbWorkChapter>(), library.readingChapters("DictZip", "Love", "KJVZip"))
        assertNull(library.readingChapters("Nope", "01.01", "KJVZip"))
    }

    @Test
    fun languages() {
        assertEquals(listOf("de", "sr-Latn", "he", "xyzzy"), listOf("deu", "srp_latn", "iw", "xyzzy").map(EbLanguage::code))
        assertEquals("Deutsch", EbLanguage.name("deu", Locale.GERMAN))
        assertEquals("Serbian (Cyrillic)", EbLanguage.name("sr-Cyrl", Locale.ENGLISH))
        assertEquals("a language the system does not know", "Alumu-Tesu", EbLanguage.name("aab", Locale.GERMAN))
        assertEquals("xyzzy", EbLanguage.name("xyzzy", Locale.GERMAN))
        assertEquals("Ελληνικά", EbLanguage.ownName("ell"))
        assertNull(EbLanguage.ownName("aab"))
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
        assertNull("no index yet", library.search("KJVZip", EbSearch("God")))
        assertEquals(Eb.ERR_CANCELLED, library.createSearchIndex("KJVZip", cancelled = { true }))
        val percents = mutableListOf<Int>()
        assertEquals(Eb.OK, library.createSearchIndex("KJVZip") { percents += it })
        assertEquals(100, percents.last())
        assertEquals(percents.sorted(), percents)
        assertTrue(library.hasSearchIndex("KJVZip"))
        assertTrue(library.searchIndexSize("KJVZip")!! > 1000)

        fun found(search: EbSearch, range: EbSearchRange = EbSearchRange.All) = library.search("KJVZip", search, range)?.map { it.text }
        assertEquals(listOf(EbSearchHit("John", 3, 16, null, false, "John 3:16", "John 3:16")),
            library.search("KJVZip", EbSearch("God so loved", EbSearch.Words.PHRASE)))
        assertEquals(listOf("John 3:16"), found(EbSearch("\"God so loved\"")))
        assertEquals(emptyList<String>(), found(EbSearch("Nicodemus Eden")))
        assertEquals(6, found(EbSearch("Nicodemus Eden", EbSearch.Words.ANY))!!.size)
        assertEquals(listOf("John 3:1", "John 3:4", "John 3:9"), found(EbSearch("nicodem", wordStarts = true)))
        assertEquals(listOf("John 3:16", "John 3:19", "John 3:35"), found(EbSearch("G25", strongs = true)))
        assertEquals(emptyList<String>(), found(EbSearch("")))
        val inJohn = library.search("KJVZip", EbSearch("God"), EbSearchRange.Book("John 3"))!!
        assertTrue(inJohn.isNotEmpty())
        assertTrue(inJohn.all { it.book == "John" })
        assertFalse(library.search("KJVZip", EbSearch("beginning"), EbSearchRange.NewTestament)!!.any { it.book == "Gen" })
        assertNull(library.search("KJVZip", EbSearch("God"), EbSearchRange.Book("Nope")))

        EbVersification.locale = "de"
        val german = library.search("KJVZip", EbSearch("\"God so loved\""))!!.first()
        assertEquals("Johannes 3:16" to "John 3:16", german.text to german.englishText)
        assertEquals(inJohn.size, found(EbSearch("God"), EbSearchRange.Book("Johannes"))!!.size)
        EbVersification.locale = null

        assertEquals("God so loved", library.didYouMean("KJVZip", EbSearch("God so lovedd")))
        assertNull(library.didYouMean("KJVZip", EbSearch("God so loved")))
        assertTrue("loved" in library.suggestions("KJVZip", EbSearch("lovedd")).first().candidates)

        val marks = library.searchMarks("KJVZip", "John 3", EbTextOptions.NONE, EbSearch("Nicodemus Eden"))
        assertEquals(List(3) { "Nicodemus".length }, marks.map { it.length })
        assertEquals(marks, library.searchMarks("KJVZip", "John", 3, EbTextOptions.NONE, EbSearch("Nicodemus")))
        assertEquals(emptyList<EbTextRange>(), library.searchMarks("Nope", "John 3", EbTextOptions.NONE, EbSearch("God")))
        library.deleteSearchIndex("KJVZip")
        assertFalse(library.hasSearchIndex("KJVZip"))
    }

    @Test
    fun steppingAndWhatAReferenceNames() {
        assertEquals(EbWorkChapter("3John", 1, 14, "3 John 1", "3 John 1"), library.step("KJVZip", "2 John 1:3", 1))
        assertNull(library.step("KJVZip", "Genesis 1", -1))
        assertNull(library.step("KJVZip", "Revelation 22", 1))
        assertNull(library.step("DictZip", "Genesis 1", 1))
        assertNull(library.step("Nope", "Genesis 1", 1))
        EbVersification.locale = "de"
        val before = library.step("KJVZip", "2. Mose 1", -1)!!
        assertEquals(listOf("1. Mose 50", "Genesis 50"), listOf(before.text, before.englishText))

        assertEquals(EbReference("Gen", "1. Mose", "Genesis", 3, 1, 5), EbVersification.reference("Genesis 3:1-5"))
        EbVersification.locale = null
        assertEquals(EbReference("3John", "3 John", "3 John", null, null, null), EbVersification.reference("III John"))
        assertNull(EbVersification.reference("Nothing 1"))

        // a book's name in full, in the locale
        EbVersification.locale = "fr"
        assertEquals(listOf("Psaumes 1:1"), EbVersification.verses("Psaumes 1:1").map { it.text })
    }

    @Test
    fun versificationAndReferences() {
        val books = EbVersification.books("KJV")
        assertEquals(66, books.size)
        assertEquals("Gen", books.first().osis)
        assertEquals(50, books.first().chapters)
        assertEquals("3 John", books.first { it.osis == "3John" }.name)
        assertTrue("NRSV" in EbVersification.systems)
        assertEquals(listOf("3 John 1:2"), EbVersification.verses("III John 2").map { it.text })
        assertEquals(listOf("Genesis 4:25", "Genesis 4:26"), EbVersification.verses("Gen 4:25-26", "KJV").map { it.text })
        assertEquals("en", EbVersification.locales.first().name)
        // a book built as the apps build one, from ScriptureViewer's books
        assertEquals("Gen", EbVersificationBook("Genesis", "Gen", false, listOf(31)).abbreviation)

        assertEquals("de", EbVersification.chooseLocale(listOf("de-AT", "en")))
        assertEquals("de", EbVersification.locale)
        val john = EbVersification.verses("Joh 3:16").single()
        assertEquals(listOf("Johannes 3:16", "John 3:16"), listOf(john.text, john.englishText))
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
        files["https://example.org/Scriptures/translations.csv"] = """
            translationId,downloadable,title,languageCode,languageName,languageNameInEnglish,Redistributable,UpdateDate,OTbooks,textDirection
            grcx,True,Greek,grc,Ἑλληνικά,Ancient Greek,True,2026-12-02,39,ltr
            deu2,True,Zweite,deu,Deutsch,"German, Standard",False,2026-12-01,0,ltr
            deu1,True,erste,deu,Deutsch,"German, Standard",True,2026-12-01,0,ltr
            zzz1,True,Other,xyzzy,Xyz,Xyzzyish,True,2026-12-01,0,rtl
        """.trimIndent().toByteArray()
        val listing = StringBuilder("<html><body><pre>")
        for (file in File(fixtures, "modules/texts/kjvzip").listFiles()!!.sortedBy { it.name }) {
            files["https://example.org/sword/modules/texts/kjvzip/${file.name}"] = file.readBytes()
            listing.append("<a href=\"${file.name}\">${file.name}</a>  02-Dec-2026 10:00  ${file.length()}\n")
        }
        files["https://example.org/sword/modules/texts/kjvzip/"] = listing.append("</pre></body></html>").toString().toByteArray()
        files["https://example.org/master.conf"] = "[Repos]\n1=HTTPSPackagePreference=Found|found.example|/sword\n".toByteArray()
        return files
    }

    /** An app's configuration of sources: one of each format, and a list to find more in. */
    private val configuration = """
        {"version": 1, "sourceLists": [{"format": "sword-master-list", "url": "https://example.org/master.conf"}],
         "sources": [{"id": "main", "caption": "Main", "format": "sword", "url": "https://example.org/main/"},
                     {"id": "test", "caption": "Bibles", "format": "usfm", "catalogue": "https://example.org/Scriptures/translations.csv",
                      "download": "https://example.org/Scriptures/{id}_usfm.zip"}]}
    """.trimIndent()

    @Test
    fun theLibrarysOwnSources() {
        val folder = File(root, "own-sources").path
        assertNull("a configuration that cannot be read", EbInstallManager.open(folder, null, "{"))
        EbInstallManager.open(folder, null)!!.use { installer ->
            val crosswire = installer.sources().first()
            assertEquals(EbSource.Format.SWORD, crosswire.format)
            assertEquals("https://crosswire.org/ftpmirror/pub/sword/raw/mods.d.tar.gz", crosswire.indexURL)
            val ebible = installer.sources().first { it.format == EbSource.Format.USFM }
            assertEquals("https://ebible.org/Scriptures/deu1_usfm.zip", ebible.downloadURL("deu1"))
            assertEquals("https://ebible.org/Scriptures/details.php?id=deu1", ebible.detailsURL("deu1"))
            assertFalse(EbSource.sword("Old", "ftp://example.org/sword").usable)
        }
    }

    @Test
    fun downloadsFromASource() {
        val statuses = mutableListOf<Pair<Long, Long>>()
        val installer = EbInstallManager.open(File(root, "installer").path, MapFetcher(source()), configuration) { _, total, done -> statuses += total to done }!!
        val target = File(root, "empty").apply { File(this, "mods.d").mkdirs() }.let { EbLibrary(it.path) }
        try {
            assertEquals("the configuration's", listOf("Main", "Bibles"), installer.sources().map { it.caption })
            val source = EbSource.sword("Test", "https://example.org/sword/")
            assertTrue(installer.add(source))
            assertFalse(installer.add(source))
            assertFalse("no scheme", installer.add(EbSource.sword("Bare", "example.org")))
            assertEquals(EbSource.sword("Test", "https://example.org/sword/", id = "Test"), installer.sources().last())
            assertEquals(EbInstallManager.REFUSED, installer.refreshSources())

            assertEquals("nothing fetched before the disclaimer", EbInstallManager.REFUSED, installer.refresh("Test"))
            installer.confirmDisclaimer()
            assertEquals(0, installer.refreshSources())
            assertEquals(listOf("Main", "Bibles", "Test", "Found"), installer.sources().map { it.caption })
            assertEquals(0, installer.refresh("Test"))
            assertEquals(statuses.last().first, statuses.last().second)

            assertNull(installer.offered("Missing", target))
            val offered = installer.offered("Test", target, Locale.GERMAN)!!
            assertEquals(listOf(EbModuleKind.BIBLE, EbModuleKind.DICTIONARY), offered.map { it.kind })
            val english = offered.first().languages.first()
            assertEquals(listOf("en", "Englisch", "English"), listOf(english.code, english.name, english.ownName))
            val kjv = english.works.first { it.info.name == "KJVZip" }
            assertEquals(EbOfferedModule.Status.NEW, kjv.status)
            assertEquals(EbModuleKind.BIBLE, kjv.info.kind)
            assertEquals(kjv, installer.offeredModule("KJVZip", "Test", target))
            assertEquals(EbOfferedModule.Status.SAME, installer.offeredModule("KJVZip", "Test", library)?.status)
            assertNull(installer.offeredModule("Nope", "Test", target))
            assertEquals("OSIS", installer.offeredConfigEntry("KJVZip", "Test", "SourceType"))
            assertNull(installer.offeredConfigEntry("KJVZip", "Test", "NoSuchKey"))
            assertEquals("KJVZip", installer.offeredAbout("KJVZip", "Test").first().text)

            assertEquals(0, installer.install("KJVZip", "Test", target))
            assertTrue(target.passage("KJVZip", "John 3:16")!![0].text.startsWith("For God so loved"))
            assertEquals(EbOfferedModule.Status.SAME, installer.offeredModule("KJVZip", "Test", target)?.status)
            assertNotEquals(0, installer.install("Nope", "Test", target))
            assertEquals(0, installer.uninstall("KJVZip", target))
            assertNull(target.info("KJVZip"))

            assertTrue(installer.remove("Test"))
            assertFalse(installer.remove("Test"))
            assertEquals("SWORD's code for a source it does not have", -10, installer.refresh("Missing"))

            // the USFM Bibles a source lists, by language in the reader's order
            val bibles = installer.sources().first { it.format == EbSource.Format.USFM }
            assertNull(bibles.detailsURL("deu1"))
            val languages = installer.usfmCatalogue(bibles, locale = Locale.GERMAN)
            assertEquals(listOf("grc", "de", "xyzzy"), languages.map { it.code })
            assertEquals(listOf("Altgriechisch", "Deutsch", "Xyzzyish"), languages.map { it.name })
            assertEquals(listOf("Ἑλληνικά", "Deutsch", "Xyz"), languages.map { it.ownName })
            assertEquals(listOf("deu1", "deu2"), languages[1].works.map { it.id })
            val record = languages[0].works[0]
            assertEquals(listOf("grc", "2026-12-02", "test"), listOf(record.languageCode, record.updateDate, record.repositoryID))
            assertEquals(39, record.oldTestamentBooks)
            assertTrue(languages[2].works[0].rightToLeft)
            val failed = assertThrows("its download is not there", EbException::class.java) {
                installer.installUsfm(bibles, record, library)
            }
            assertEquals(Eb.ERR_FETCH, failed.status)
        } finally {
            target.close()
            installer.close()
        }
    }
}
