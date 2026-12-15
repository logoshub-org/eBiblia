// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

// Encoded text, version 2, read into the model: the bytes the library writes of a text (crates/ebtext/src/encoded.rs, and
// docs/ARCHITECTURE.md §5, which set out the layout), read field for field. A text made in Kotlin is encoded by the library,
// from its JSON.
//
// Little-endian; every section starts at a multiple of 8.
// - Header (16 bytes): "EBTX", the version (u16), flags (u16), the number of sections (u32), 0 (u32); then per section its id,
//   offset and length (three u32). A section not known is skipped; one not there is empty.
// - TEXT (1): UTF-16LE. SPANS (2): the count, then columns start, length, value (u32) and kind (u16). VERSES (3): five u32 each
//   (verse, start, length, a bridge's last verse or 0, label). NOTES (4): five u32 each (id, text, kind, the first of its
//   references in REFS and their count). WORDS (5): four u32 each. STRINGS (6): the count, count + 1 offsets, UTF-8. LEX (7):
//   four counts, then Strong's numbers (three u32), codes (four u32), words' data (six u32) and the list. REFS (8): string
//   indexes. IDENTITY (9): work, versification, book, chapter. NONE is 0xFFFFFFFF.
//
// A u32 is read into a Long, so that a count or offset past what an Int holds is refused rather than read as negative.

internal class EbEncodedText(
    val text: String,
    val spans: List<EbScriptureText.Span>,
    val verses: List<EbScriptureText.VerseRange>,
    val notes: List<EbScriptureText.Note>,
    val words: List<EbScriptureText.WordAnchor>,
    val identity: EbPassageIdentity?,
) {
    private class Bytes(val b: ByteArray) {
        val count = b.size

        fun check(at: Long, length: Long) {
            if (at < 0 || length < 0 || at + length > count) corrupt("a value past the end")
        }

        fun u16(at: Long): Int {
            check(at, 2)
            val i = at.toInt()
            return (b[i].toInt() and 0xFF) or ((b[i + 1].toInt() and 0xFF) shl 8)
        }

        fun u32(at: Long): Long {
            check(at, 4)
            val i = at.toInt()
            return ((b[i].toLong() and 0xFF) or ((b[i + 1].toLong() and 0xFF) shl 8) or ((b[i + 2].toLong() and 0xFF) shl 16) or
                ((b[i + 3].toLong() and 0xFF) shl 24))
        }

        /** A u32 that is a value of the model (a verse, an offset): an Int. */
        fun int(at: Long): Int = u32(at).let { if (it > Int.MAX_VALUE) corrupt("a value too large") else it.toInt() }

        fun utf16(at: Long, length: Long): String {
            check(at, length)
            if (length % 2 != 0L) corrupt("the text is not UTF-16")
            return String(b, at.toInt(), length.toInt(), Charsets.UTF_16LE)
        }

        fun utf8(at: Long, length: Long): String {
            check(at, length)
            return String(b, at.toInt(), length.toInt(), Charsets.UTF_8)
        }
    }

    companion object {
        /** The version this reader reads. */
        const val VERSION = 2
        private const val NONE = 0xFFFF_FFFFL
        private val roles = EbParagraphRole.entries.associateBy { it.name }

        private fun corrupt(what: String): Nothing = throw IllegalArgumentException("encoded text: $what")

        fun read(bytes: ByteArray): EbEncodedText {
            val b = Bytes(bytes)
            if (b.count < 16 || bytes[0] != 0x45.toByte() || bytes[1] != 0x42.toByte() || bytes[2] != 0x54.toByte() ||
                bytes[3] != 0x58.toByte()) throw IllegalArgumentException("not encoded text")   // "EBTX"
            val version = b.u16(4)
            if (version != VERSION) throw IllegalArgumentException("encoded text version $version, not $VERSION")
            val sectionCount = b.u32(8)
            if (sectionCount > (b.count - 16) / 12) corrupt("too many sections")

            val starts = LongArray(10) { -1 }
            val lengths = LongArray(10)
            for (i in 0 until sectionCount.toInt()) {
                val at = 16L + 12 * i
                val id = b.u32(at)
                val offset = b.u32(at + 4)
                val length = b.u32(at + 8)
                if (offset + length > b.count) corrupt("a section past the end")
                if (id in 1..9) {
                    starts[id.toInt()] = offset
                    lengths[id.toInt()] = length
                }
            }

            // STRINGS
            val strings = ArrayList<String>()
            if (starts[6] >= 0) {
                val at = starts[6]
                val n = b.u32(at)
                if (n > lengths[6] / 4) corrupt("too many strings")
                val blob = at + 4 + 4 * (n + 1)
                for (k in 0 until n.toInt()) {
                    val from = b.u32(at + 4 + 4L * k)
                    val to = b.u32(at + 8 + 4L * k)
                    if (to < from || blob + to > at + lengths[6]) corrupt("a string past its section")
                    strings.add(b.utf8(blob + from, to - from))
                }
            }
            fun string(index: Long): String = if (index < strings.size) strings[index.toInt()] else corrupt("a string that is not there")
            fun optionalString(index: Long): String? = if (index == NONE) null else string(index)

            // LEX
            val numbers = ArrayList<EbStrongsNumber>()
            val codes = ArrayList<EbMorphologyCode>()
            val data = ArrayList<EbLexicalData>()
            if (starts[7] >= 0) {
                val lex = starts[7]
                val numberCount = b.u32(lex)
                val codeCount = b.u32(lex + 4)
                val dataCount = b.u32(lex + 8)
                val listCount = b.u32(lex + 12)
                if (16 + 4 * (3 * numberCount + 4 * codeCount + 6 * dataCount + listCount) > lengths[7]) corrupt("LEX past its section")
                var at = lex + 16
                repeat(numberCount.toInt()) {
                    val language = when (b.u32(at)) {
                        1L -> EbStrongsNumber.Language.GREEK
                        2L -> EbStrongsNumber.Language.HEBREW
                        else -> null
                    }
                    numbers.add(EbStrongsNumber(language, b.int(at + 4), optionalString(b.u32(at + 8))))
                    at += 12
                }
                repeat(codeCount.toInt()) {
                    val scheme = when (b.u32(at)) {
                        1L -> EbMorphologyCode.Scheme.Robinson
                        2L -> EbMorphologyCode.Scheme.Oshm
                        3L -> EbMorphologyCode.Scheme.Packard
                        4L -> EbMorphologyCode.Scheme.StrongsMorph
                        5L -> EbMorphologyCode.Scheme.UnfoldingWord
                        else -> EbMorphologyCode.Scheme.Other(optionalString(b.u32(at + 4)) ?: "")
                    }
                    codes.add(EbMorphologyCode(scheme, string(b.u32(at + 8)), optionalString(b.u32(at + 12))))
                    at += 16
                }
                val list = at + 24 * dataCount
                fun items(row: Long, column: Long): List<Long> {
                    val first = b.u32(row + column)
                    val count = b.u32(row + column + 4)
                    if (first + count > listCount) corrupt("a word's data past the list")
                    return (0 until count.toInt()).map { b.u32(list + 4 * (first + it)) }
                }
                for (k in 0 until dataCount.toInt()) {
                    val row = at + 24L * k
                    data.add(EbLexicalData(
                        items(row, 0).map { if (it < numbers.size) numbers[it.toInt()] else corrupt("a Strong's number that is not there") },
                        items(row, 8).map { if (it < codes.size) codes[it.toInt()] else corrupt("a morphology code that is not there") },
                        items(row, 16).map(::string),
                    ))
                }
            }

            // REFS
            val references = ArrayList<String>()
            if (starts[8] >= 0) {
                val n = b.u32(starts[8])
                if (4 + 4 * n > lengths[8]) corrupt("REFS past its section")
                for (k in 0 until n.toInt()) references.add(string(b.u32(starts[8] + 4 + 4L * k)))
            }

            val text = if (starts[1] >= 0) b.utf16(starts[1], lengths[1]) else ""

            // SPANS
            val spans = ArrayList<EbScriptureText.Span>()
            if (starts[2] >= 0) {
                val at = starts[2]
                val n = b.u32(at)
                if (4 + 14 * n > lengths[2]) corrupt("SPANS past its section")
                spans.ensureCapacity(n.toInt())
                for (k in 0 until n.toInt()) {
                    val value = b.u32(at + 4 + 4 * (2 * n + k))
                    val attribute: EbScriptureText.Attribute? = when (b.u16(at + 4 + 12 * n + 2L * k)) {
                        // a role not known: an ordinary paragraph
                        1 -> roles[string(value)]?.let { EbScriptureText.Attribute.Block(it) }
                        2 -> EbScriptureText.Attribute.VerseNumber(b.int(at + 4 + 4 * (2 * n + k)))
                        3 -> EbScriptureText.Attribute.RedLetter
                        4 -> EbScriptureText.Attribute.Small
                        5 -> EbScriptureText.Attribute.Bold
                        6 -> EbScriptureText.Attribute.Italic
                        7 -> EbScriptureText.Attribute.Strongs(
                            if (value < numbers.size) numbers[value.toInt()] else corrupt("a Strong's number that is not there"))
                        8 -> EbScriptureText.Attribute.Morph(
                            if (value < codes.size) codes[value.toInt()] else corrupt("a morphology code that is not there"))
                        9 -> EbScriptureText.Attribute.Word(
                            if (value < data.size) data[value.toInt()] else corrupt("a word's data that is not there"))
                        10 -> EbScriptureText.Attribute.Footnote(string(value))
                        11 -> EbScriptureText.Attribute.Link(string(value))
                        12 -> EbScriptureText.Attribute.DivineName
                        13 -> EbScriptureText.Attribute.Superscript
                        14 -> EbScriptureText.Attribute.Ruby(string(value))
                        else -> null   // a kind not known: its text shows plain
                    }
                    if (attribute != null) spans.add(EbScriptureText.Span(b.int(at + 4 + 4L * k), b.int(at + 4 + 4 * (n + k)), attribute))
                }
            }

            // VERSES
            val verses = ArrayList<EbScriptureText.VerseRange>()
            if (starts[3] >= 0) {
                val n = b.u32(starts[3])
                if (4 + 20 * n > lengths[3]) corrupt("VERSES past its section")
                for (k in 0 until n.toInt()) {
                    val at = starts[3] + 4 + 20L * k
                    val last = b.int(at + 12)
                    verses.add(EbScriptureText.VerseRange(b.int(at), b.int(at + 4), b.int(at + 8), if (last == 0) null else last,
                        optionalString(b.u32(at + 16))))
                }
            }

            // NOTES
            val notes = ArrayList<EbScriptureText.Note>()
            if (starts[4] >= 0) {
                val n = b.u32(starts[4])
                if (4 + 20 * n > lengths[4]) corrupt("NOTES past its section")
                for (k in 0 until n.toInt()) {
                    val at = starts[4] + 4 + 20L * k
                    val first = b.u32(at + 12)
                    val count = b.u32(at + 16)
                    if (first + count > references.size) corrupt("a note's references past REFS")
                    notes.add(EbScriptureText.Note(string(b.u32(at)), string(b.u32(at + 4)),
                        references.subList(first.toInt(), (first + count).toInt()).toList(),
                        if (b.u32(at + 8) == 1L) EbScriptureText.Note.Kind.CROSS_REFERENCE else EbScriptureText.Note.Kind.FOOTNOTE))
                }
            }

            // WORDS
            val words = ArrayList<EbScriptureText.WordAnchor>()
            if (starts[5] >= 0) {
                val n = b.u32(starts[5])
                if (4 + 16 * n > lengths[5]) corrupt("WORDS past its section")
                words.ensureCapacity(n.toInt())
                for (k in 0 until n.toInt()) {
                    val at = starts[5] + 4 + 16L * k
                    words.add(EbScriptureText.WordAnchor(b.int(at), b.int(at + 4), b.int(at + 8), b.int(at + 12)))
                }
            }

            // IDENTITY
            var identity: EbPassageIdentity? = null
            if (starts[9] >= 0) {
                val at = starts[9]
                if (lengths[9] < 16) corrupt("IDENTITY past its section")
                val chapter = b.u32(at + 12)
                identity = EbPassageIdentity(string(b.u32(at)), string(b.u32(at + 4)), string(b.u32(at + 8)),
                    if (chapter == NONE) null else b.int(at + 12))
            }
            return EbEncodedText(text, spans, verses, notes, words, identity)
        }
    }
}
