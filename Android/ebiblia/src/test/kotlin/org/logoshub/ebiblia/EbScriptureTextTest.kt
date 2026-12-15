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
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/**
 * The text model in Kotlin: its reader against the library's own reading of every fixture text, and each rule called once
 * through JNI. The rules themselves are tested in Rust (crates/ebtext), over the fixtures and the corpus.
 */
class EbScriptureTextTest {
    // on the computer, the repository; on a device, the fixtures tools/run_android_tests.sh pushes
    private val repository = File(System.getProperty("ebiblia.repository") ?: "/data/local/tmp/ebiblia-test")
    private val fixtures = File(repository, "crates/ebsword/tests/fixtures")
    private lateinit var root: File
    private lateinit var library: EbLibrary

    @Before
    fun open() {
        EbVersification.locale = null
        root = Files.createTempDirectory("ebiblia-text").toFile()
        File(fixtures, "mods.d").copyRecursively(File(root, "library/mods.d"))
        File(fixtures, "modules").copyRecursively(File(root, "library/modules"))
        library = EbLibrary(File(root, "library").path, null, null)
    }

    @After
    fun close() {
        library.close()
        root.deleteRecursively()
    }

    private val shown = EbTextOptions.HEADINGS + EbTextOptions.FOOTNOTES + EbTextOptions.CROSS_REFERENCES + EbTextOptions.RED_LETTER

    /** John 3 of the KJV fixture, with what it can show. */
    private fun john3(options: EbTextOptions = shown) = library.text("KJVZip", "John", 3, options)!!

    /** JSON as plain values, to compare: objects as maps, arrays as lists, numbers as Longs or Doubles. */
    private fun plain(value: Any?): Any? = when (value) {
        is JSONObject -> value.keys().asSequence().associateWith { plain(value.get(it)) }
        is JSONArray -> (0 until value.length()).map { plain(value.get(it)) }
        is Number -> if (value is Double || value is Float) value.toDouble() else value.toLong()
        JSONObject.NULL -> null
        else -> value
    }

    /** The reader read [text] as the library reads it: its values written as JSON are the library's JSON of its bytes, and the
     *  same values encoded by the library are the same bytes. */
    private fun check(text: EbScriptureText, name: String) {
        assertEquals(name, plain(JSONObject(text.json())), plain(JSONObject(EbScriptureText.json(text))))
        val made = EbScriptureText(text.text, text.spans, text.verses, text.notes, text.words, text.identity)
        assertArrayEquals(name, text.encoded(), made.encoded())
        assertEquals(name, text, EbScriptureText.fromEncoded(made.encoded()))
    }

    @Test
    fun everyFixtureTextReadsAsTheLibraryReadsIt() {
        var texts = 0
        val kinds = HashSet<String>()
        fun take(text: EbScriptureText, name: String) {
            check(text, name)
            texts++
            text.spans.mapTo(kinds) { it.attribute.kindName }
        }
        val optionSets = listOf(EbTextOptions.NONE, shown,
            EbTextOptions.HEADINGS + EbTextOptions.STRONGS + EbTextOptions.MORPHOLOGY + EbTextOptions.VERSE_PER_LINE)
        for (book in EbVersification.books("KJV")) {
            for (chapter in 1..book.versesPerChapter.size) {
                for (options in optionSets) {
                    library.text("KJVZip", book.osis, chapter, options)?.let { take(it, "${book.osis} $chapter ${options.bits}") }
                }
            }
        }
        take(library.verseText("KJVZip", "John", 3, 16, EbTextOptions.NONE)!!, "John 3:16")
        for (key in library.dictionaryKeys("DictZip")) take(library.entryText("DictZip", key)!!, key)
        val example = File(repository, "crates/ebtext/tests/fixtures/provider_example.json").readText()
        take(EbScriptureText.fromJson(example), "provider_example.json")
        assertTrue(texts > 10)
        assertTrue(kinds.sorted().toString(), kinds.containsAll(listOf("block", "verseNumber", "redLetter", "strongs", "morph", "word",
            "footnote", "link", "divineName")))
    }

    @Test
    fun theReaderRefusesWhatIsNotEncodedText() {
        assertThrows(IllegalArgumentException::class.java) { EbScriptureText.fromEncoded("not encoded text at all".toByteArray()) }
        val bytes = john3().encoded()
        assertThrows(IllegalArgumentException::class.java) { EbScriptureText.fromEncoded(bytes.copyOf(bytes.size / 2)) }
        val later = bytes.copyOf().also { it[4] = 3 }
        assertThrows(IllegalArgumentException::class.java) { EbScriptureText.fromEncoded(later) }
    }

    @Test
    fun theTextsRules() {
        val text = john3()
        // a tap on verse 16's number, and on nothing
        val sixteen = text.verseRange(16)!!
        val tap = text.tapTarget(sixteen.start)!!
        assertEquals(EbTapKind.VERSE, tap.kind)
        assertEquals("16", tap.key)
        assertEquals(16, tap.context.verse)
        assertEquals(text.identity, tap.context.passage)
        assertNull(text.tapTarget(-1))
        assertNull(text.tapTarget(text.text.length + 10))
        // a word with its Strong's number and code
        val strongs = john3(EbTextOptions.STRONGS + EbTextOptions.MORPHOLOGY)
        val word = strongs.text.indices.asSequence().mapNotNull { strongs.tapTarget(it) }.first { it.kind == EbTapKind.WORD }
        assertNotNull(word.lexicalData)
        assertNotNull(word.context.wordReference)

        // copying a verse, a range, and nothing
        val copied = text.copiedText(16)!!
        assertTrue(copied.text, copied.text.startsWith("16 For God so loved the world"))
        assertEquals(16..16, copied.verses)
        assertTrue(copied.takesInVerseNumber)
        assertEquals(copied, text.copiedText(sixteen.start, sixteen.length))
        assertNull(text.copiedText(99))
        assertEquals(EbCopiedText("", null), text.copiedText(5, 0))
        assertEquals("John 3:16\n" + copied.text, text.copiedText(16) { "John 3:${it.first}" })

        // highlights
        val painted = text.resolve(listOf(EbHighlight(EbHighlight.Target.Verse(16), EbHighlightStyle.bookmark("#FFCC00")),
            EbHighlight(EbHighlight.Target.Range(0, 4), EbHighlightStyle.SEARCH),
            EbHighlight(EbHighlight.Target.Verse(99), EbHighlightStyle.SEARCH)))
        assertEquals(2, painted.size)
        assertEquals(EbHighlightStyle.bookmark("#FFCC00"), painted[0].style)
        assertEquals(sixteen.start + sixteen.length, painted[0].start + painted[0].length)
        assertEquals(EbResolvedHighlight(0, 4, EbHighlightStyle.SEARCH), painted[1])

        // validation, JSON and a heading
        assertEquals(emptyList<String>(), text.validationProblems())
        assertEquals(text, EbScriptureText.fromJson(text.json()))
        assertThrows(EbException::class.java) { EbScriptureText.fromJson("{\"spans\": []}") }
        val headed = text.prependingHeading("Nicodemus")
        assertTrue(headed.text.startsWith("Nicodemus\n"))
        assertEquals(EbScriptureText.Span(0, 9, EbScriptureText.Attribute.Block(EbParagraphRole.s1)), headed.spans.first())
        assertEquals(sixteen.start + 10, headed.verseRange(16)?.start)
        assertEquals(text, text.prependingHeading("  "))
        // every role is one the library knows, by the same name
        for (role in EbParagraphRole.entries) {
            assertEquals(role.name, EbScriptureText.Attribute.Block(role), text.prependingHeading("A", role).spans.first().attribute)
        }
        assertEquals(EbParagraphRole.mt1, EbParagraphRole.named("mt"))
        assertNull(EbParagraphRole.named("zz"))

        // a detail pane's sections as one text
        val entry = library.entryText("DictZip", library.dictionaryKeys("DictZip").first())!!
        val combined = EbDetailContent("Both", listOf(EbDetailContent.Section("One", entry), EbDetailContent.Section(null, text))).combined
        assertTrue(combined.text.startsWith("One\n" + entry.text + "\n\n" + text.text.take(10)))
        assertEquals(EbScriptureText.Span(0, 3, EbScriptureText.Attribute.Bold), combined.spans.first())
        assertEquals(emptyList<EbScriptureText.VerseRange>(), combined.verses)
        assertEquals((1..text.notes.size + entry.notes.size).map { "d$it" }, combined.notes.map { it.id })
        assertEquals(EbScriptureText(), EbDetailContent("", emptyList()).combined)
    }

    @Test
    fun aTextMadeHere() {
        // as an app makes a message or a list of links: encoded when a rule first needs it, again after a change
        var made = EbScriptureText("See John 3:16.", listOf(EbScriptureText.Span(4, 9, EbScriptureText.Attribute.Link("John.3.16"))))
        assertEquals("John.3.16", made.tapTarget(6)?.key)
        assertEquals(emptyList<String>(), made.validationProblems())
        made = made.copy(text = made.text + " And 1 John 4:8.",
            spans = made.spans + EbScriptureText.Span(19, 10, EbScriptureText.Attribute.Link("1John.4.8")))
        assertEquals("1John.4.8", made.tapTarget(20)?.key)
        assertEquals(made, EbScriptureText.fromEncoded(made.encoded()))
        // spans are put in order
        made = made.copy(spans = made.spans + EbScriptureText.Span(0, 3, EbScriptureText.Attribute.Bold))
        assertEquals(EbScriptureText.Attribute.Bold, made.spans.first().attribute)

        // a text the library's model cannot hold has nothing to tap or paint, and says why
        val broken = EbScriptureText("abc", listOf(EbScriptureText.Span(-1, 2, EbScriptureText.Attribute.Bold)))
        assertThrows(EbException::class.java) { broken.encoded() }
        assertNull(broken.tapTarget(0))
        assertEquals(emptyList<EbResolvedHighlight>(), broken.resolve(listOf(EbHighlight(EbHighlight.Target.Range(0, 1), EbHighlightStyle.SEARCH))))
        assertEquals(1, broken.validationProblems().size)
        // one the model holds but whose ranges are wrong
        val wrong = EbScriptureText("abc", listOf(EbScriptureText.Span(1, 9, EbScriptureText.Attribute.Footnote("n9"))))
        assertEquals(2, wrong.validationProblems().size)
    }

    @Test
    fun theStyleSheet() {
        val classic = EbStyleSheet.classic
        assertEquals(2.0, classic.block(EbParagraphRole.q2).firstLineIndent, 0.0)
        assertEquals(1.4, classic.lineHeight, 0.0)
        assertEquals(classic, EbStyleSheet.fromJson(classic.json()))
        val text = library.text("KJVZip", "Gen", 1, EbTextOptions.HEADINGS)!!
        val blocks = classic.resolveBlocks(text)
        assertTrue(blocks.isNotEmpty())
        for (block in blocks) {
            assertEquals(classic.block(block.role), block.style)
            val role = (text.spans.first { it.start == block.start && it.attribute is EbScriptureText.Attribute.Block }.attribute
                as EbScriptureText.Attribute.Block).role
            assertEquals(role, block.role)
        }
        // a host's own sheet
        val role = blocks[0].role
        val mine = classic.copy(blocks = classic.blocks + (role to EbStyleSheet.Block(sizeScale = 2.0, bold = true, spaceBefore = 1.0)))
        assertEquals(2.0, mine.resolveBlocks(text)[0].style.sizeScale, 0.0)
        assertEquals(1.0, mine.resolveBlocks(text)[0].spaceBefore, 0.0)
        // the classic blocks are not sent (the library's own are used): the same as when they are, here through a role the
        // chapter does not have
        val unused = EbParagraphRole.entries.first { r -> blocks.none { it.role == r } }
        val sent = classic.copy(blocks = classic.blocks + (unused to EbStyleSheet.Block(sizeScale = 3.0)))
        assertEquals(blocks, sent.resolveBlocks(text))
        assertEquals(blocks, classic.copy(lineHeight = 2.0).resolveBlocks(text))
    }
}
