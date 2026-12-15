// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

import org.json.JSONArray
import org.json.JSONObject

// The text the reader shows: a chapter, a dictionary's entry, what a commentary says on a verse, as plain values. One string
// and labelled ranges of it: spans carry meaning, never fonts or colours, and the platform's styler resolves them. Every offset
// counts UTF-16 code units, as Kotlin's String does.
//
// Order: `spans` are in start order (the longer first where two start together, else as given), `verses` and `words` in start
// order. The library's texts come in that order; a text made here is put in it.
//
// The text's rules are calls over its encoded bytes, which a text from the library keeps; a text made here is encoded when a
// rule first needs it. A text the library's model cannot hold (a negative offset, length or number) has nothing to tap, copy
// or paint.

/** A text: [text] and what labels its ranges. Equal texts have equal values; the bytes kept for the rules are not compared. */
class EbScriptureText private constructor(
    /** The whole chapter or entry as plain text; "\n" separates paragraphs. */
    val text: String,
    spans: List<Span>,
    verses: List<VerseRange>,
    /** The notes the footnote spans name; their text is not part of [text], the span marks where the note's marker is. */
    val notes: List<Note>,
    words: List<WordAnchor>,
    /** Which chapter this is, when the library said; needed to name a word durably ([reference]). */
    val identity: EbPassageIdentity?,
    bytes: ByteArray?,
) {
    constructor(
        text: String = "",
        spans: List<Span> = emptyList(),
        verses: List<VerseRange> = emptyList(),
        notes: List<Note> = emptyList(),
        words: List<WordAnchor> = emptyList(),
        identity: EbPassageIdentity? = null,
    ) : this(text, spans, verses, notes, words, identity, null)

    /** Half-open UTF-16 ranges carrying meaning, in start order (the longer first where two start together). */
    val spans: List<Span> = ordered(spans)
    /** Verse number to range, for scrolling to a verse and following the reader's place. A verse's range starts at its number
     *  and runs to the next verse's (trailing white space left out). Empty for a text without verses. */
    val verses: List<VerseRange> = inStartOrder(verses) { it.start }
    /** Every word of Bible text, in order. Saved highlights, notes and selections name a word by its verse and index, which
     *  do not move when the options do; offsets do. */
    val words: List<WordAnchor> = inStartOrder(words) { it.start }

    /** The encoded bytes, made from the text's JSON when it was made here; null when the library's model cannot hold it. */
    private val encodedBytes: Lazy<ByteArray?> =
        if (bytes != null) lazyOf(bytes) else lazy { runCatching { EbNative.textFromJson(json(this)) }.getOrNull() }

    /** The bytes the rules are called over. */
    internal val bytes: ByteArray? get() = encodedBytes.value

    /** The text's encoded bytes, which [fromEncoded] reads (a copy). Throws [EbException] for a text the library's model cannot
     *  hold: a negative offset, length or number. */
    fun encoded(): ByteArray = bytes?.copyOf() ?: EbNative.textFromJson(json(this))

    fun copy(
        text: String = this.text,
        spans: List<Span> = this.spans,
        verses: List<VerseRange> = this.verses,
        notes: List<Note> = this.notes,
        words: List<WordAnchor> = this.words,
        identity: EbPassageIdentity? = this.identity,
    ) = EbScriptureText(text, spans, verses, notes, words, identity)

    override fun equals(other: Any?): Boolean = this === other || (other is EbScriptureText && text == other.text &&
        spans == other.spans && verses == other.verses && notes == other.notes && words == other.words && identity == other.identity)

    override fun hashCode(): Int = listOf(text, spans, verses, notes, words, identity).hashCode()

    override fun toString(): String =
        "EbScriptureText(${text.length} units, ${spans.size} spans, ${verses.size} verses, ${notes.size} notes, ${words.size} words, $identity)"

    /** One span: in JSON flat, its start, length and kind, and the one value that kind carries. */
    data class Span(val start: Int, val length: Int, val attribute: Attribute)

    sealed interface Attribute {
        /** A heading, poetry line, list item or other paragraph with a role. An ordinary paragraph has no span; "\n" alone
         *  separates it. */
        data class Block(val role: EbParagraphRole) : Attribute
        data class VerseNumber(val verse: Int) : Attribute
        data object RedLetter : Attribute
        data object Small : Attribute
        data object Bold : Attribute
        data object Italic : Attribute
        /** A marker showing a Strong's number ("<07225>"), with the number it shows. */
        data class Strongs(val number: EbStrongsNumber) : Attribute
        /** A marker showing a morphology code ("(N-NSF)"), with the code it shows. */
        data class Morph(val code: EbMorphologyCode) : Attribute
        /** A word carrying its lexical data; its text is styled as usual, and this makes it tappable. */
        data class Word(val data: EbLexicalData) : Attribute
        data class Footnote(val id: String) : Attribute
        data class Link(val target: String) : Attribute
        /** The divine name, conventionally in small capitals. */
        data object DivineName : Attribute
        /** Raised text: an ordinal's ending, a footnote's number in the text. */
        data object Superscript : Attribute
        /** Base text with a gloss set over it: how to read the base, as a Chinese character's pinyin. */
        data class Ruby(val gloss: String) : Attribute

        /** The kind's name in the text's JSON ("verseNumber"). */
        val kindName: String
            get() = when (this) {
                is Block -> "block"
                is VerseNumber -> "verseNumber"
                RedLetter -> "redLetter"
                Small -> "small"
                Bold -> "bold"
                Italic -> "italic"
                is Strongs -> "strongs"
                is Morph -> "morph"
                is Word -> "word"
                is Footnote -> "footnote"
                is Link -> "link"
                DivineName -> "divineName"
                Superscript -> "superscript"
                is Ruby -> "ruby"
            }
    }

    /** One verse of the text, or a bridge of several (USFM `\v 1-2`). [verse] is the first in either case, so words,
     *  references, scrolling and highlights key on it. [lastVerse]: the last verse of a bridge (2 for `1-2`), null for a single
     *  verse (and for one not after [verse]). [label]: the number as printed where it is not just the verse or the bridge (USFM
     *  `\vp`, or a part such as "3a"); null to print the number. */
    class VerseRange(val verse: Int, val start: Int, val length: Int, lastVerse: Int? = null, val label: String? = null) {
        val lastVerse: Int? = lastVerse?.takeIf { it > verse }

        /** The last verse the range holds: [lastVerse] for a bridge, otherwise [verse]. */
        val endVerse: Int get() = lastVerse ?: verse

        /** Whether the range holds this verse (any verse of a bridge). */
        fun contains(verse: Int): Boolean = verse >= this.verse && verse <= endVerse

        /** The number to show: the label, the bridge ("1-2") or the verse. */
        val displayNumber: String get() = label ?: lastVerse?.let { "$verse-$it" } ?: verse.toString()

        fun copy(verse: Int = this.verse, start: Int = this.start, length: Int = this.length, lastVerse: Int? = this.lastVerse,
            label: String? = this.label) = VerseRange(verse, start, length, lastVerse, label)

        override fun equals(other: Any?): Boolean = other is VerseRange && verse == other.verse && start == other.start &&
            length == other.length && lastVerse == other.lastVerse && label == other.label

        override fun hashCode(): Int = listOf(verse, start, length, lastVerse, label).hashCode()

        override fun toString(): String = "VerseRange(verse=$verse, start=$start, length=$length, lastVerse=$lastVerse, label=$label)"
    }

    /** A note: [text] with its white space collapsed, the OSIS [references] it cites ("Exod.25.5"). */
    data class Note(val id: String, val text: String, val references: List<String> = emptyList(), val kind: Kind = Kind.FOOTNOTE) {
        enum class Kind { FOOTNOTE, CROSS_REFERENCE }
    }

    /** One word of Bible text: its verse, its place in the verse (from 0) and its UTF-16 range, without the punctuation
     *  around it. */
    data class WordAnchor(val verse: Int, val index: Int, val start: Int, val length: Int)

    /** The text of a UTF-16 range, such as a verse's; null for a range not inside the text. */
    fun substring(start: Int, length: Int): String? =
        if (start < 0 || length < 0 || start + length > text.length) null else text.substring(start, start + length)

    /** The verse range that holds this verse: the verse, the bridge it is part of, or its first part when it comes in parts
     *  (USFM `\v 14a` … `\v 14b`). */
    fun verseRange(containing: Int): VerseRange? = verses.firstOrNull { it.contains(containing) }

    /** The durable name of one of the text's words; null when the text has no identity. */
    fun reference(anchor: WordAnchor): EbWordReference? = identity?.let { EbWordReference(it, anchor.verse, anchor.index) }

    /** The word a saved name points to in this text; null when it names another passage (work, versification, book or
     *  chapter) or a word not shown under the present options. */
    fun anchor(reference: EbWordReference): WordAnchor? =
        if (reference.passage != identity) null else words.firstOrNull { it.verse == reference.verse && it.index == reference.index }

    // ---- The text's rules, each a call over the text's encoded bytes

    /** A rule's answer over the text's bytes, as JSON; null when the text cannot be held or the call fails. */
    private fun rule(body: (ByteArray) -> ByteArray): Any? {
        val bytes = bytes ?: return null
        return try {
            body(bytes).json()
        } catch (e: EbException) {
            null
        }
    }

    /** What a tap at a UTF-16 offset lands on: the most specific of what lies there (a marker over a link, a link over a verse
     *  number, a verse number over a word); null when nothing there can be tapped. */
    fun tapTarget(offset: Int): EbTapTarget? =
        if (offset < 0) null else (rule { EbNative.textTap(it, offset) } as? JSONObject)?.let(EbTapTarget::of)

    /** A UTF-16 range as copied: the words, without notes' letters, markers or word joiners, verse numbers plain and set apart
     *  by a space, the spaces in each line collapsed and empty lines at either end left out. The range is clipped to the text. */
    fun copiedText(start: Int, length: Int): EbCopiedText =
        (rule { EbNative.textCopied(it, start.toLong(), length.toLong()) } as? JSONObject)?.let(EbCopiedText::of)
            ?: EbCopiedText("", null)

    /** One verse as copied (a bridge's whole, or a verse in parts from its first part to the end of its last); null when the
     *  text has no such verse. */
    fun copiedText(verse: Int): EbCopiedText? =
        if (verse < 0) null else (rule { EbNative.textCopiedVerse(it, verse) } as? JSONObject)?.let(EbCopiedText::of)

    /** One verse as copied, with a line above it naming the verses it holds ([referenceLine] makes it; null or empty for
     *  none); null when the text has no such verse. */
    fun copiedText(verse: Int, referenceLine: (IntRange) -> String?): String? {
        val copied = copiedText(verse) ?: return null
        val line = copied.verses?.let(referenceLine)
        return if (line.isNullOrEmpty()) copied.text else line + "\n" + copied.text
    }

    /** Where highlights paint, in their order. A verse is painted from its number to its end (a bridge's whole, a verse in
     *  parts every part); a verse the text does not hold, and a range not wholly inside the text or empty, paint nothing. */
    fun resolve(highlights: List<EbHighlight>): List<EbResolvedHighlight> {
        val given = JSONArray(highlights.map { it.json() })
        return (rule { EbNative.textHighlights(it, given.toString()) } as? JSONArray).objects().map(EbResolvedHighlight::of)
    }

    /** What in the text breaks the model's rules, a line each (the first 100 at most), for a provider to check what it
     *  makes; empty when it keeps them all. */
    fun validationProblems(): List<String> {
        try {
            encoded()
        } catch (e: EbException) {
            return listOf("the text cannot be held: ${String(e.json, Charsets.UTF_8)}")
        }
        return (rule { EbNative.textProblems(it) } as? JSONArray).strings()
    }

    /** The text as JSON, in the form [fromJson] reads. Throws [EbException] for a text the library's model cannot hold. */
    fun json(): String = String(EbNative.textJson(bytes ?: encoded()), Charsets.UTF_8)

    /** The text with [heading] on a line of its own above it, in [role]: a dictionary's entry under its word. Everything that
     *  points into the text moves down; a heading blank once trimmed changes nothing. */
    fun prependingHeading(heading: String, role: EbParagraphRole = EbParagraphRole.s1): EbScriptureText {
        val bytes = bytes ?: return this
        return try {
            fromEncoded(EbNative.textPrependingHeading(bytes, heading, role.name))
        } catch (e: EbException) {
            this
        }
    }

    companion object {
        /** A text from its encoded bytes, as the library gives them ([encoded]). Throws [IllegalArgumentException] for bytes
         *  that are not encoded text, of another version, or cut short. */
        fun fromEncoded(encoded: ByteArray): EbScriptureText {
            val parts = EbEncodedText.read(encoded)
            return EbScriptureText(parts.text, parts.spans, parts.verses, parts.notes, parts.words, parts.identity, encoded.copyOf())
        }

        /** A text from JSON (another provider's text, for the same viewer): `{"text", "spans", "verses", "notes", "words",
         *  "identity"}`, as `ebiblia.h` sets out under `eb_text_json`. Only `text` is required; a span of a kind not known, or a
         *  block of a role not known, is left out. Throws [EbException] for JSON that is not a text. */
        fun fromJson(json: String): EbScriptureText = fromEncoded(EbNative.textFromJson(json))

        /** The spans in the model's order: by start, the longer first where two start together, else as given. */
        private fun ordered(spans: List<Span>): List<Span> {
            val inOrder = (1 until spans.size).all { i ->
                val before = spans[i - 1]
                val span = spans[i]
                !(span.start < before.start || (span.start == before.start && span.length > before.length))
            }
            return if (inOrder) spans.toList() else spans.sortedWith(compareBy<Span> { it.start }.thenByDescending { it.length })
        }

        /** Items in start order, the order given where two start together (the sort is stable). */
        private fun <T> inStartOrder(items: List<T>, start: (T) -> Int): List<T> =
            if ((1 until items.size).all { start(items[it - 1]) <= start(items[it]) }) items.toList() else items.sortedBy(start)

        /** The text in the JSON form the library reads (`eb_text_from_json`). */
        internal fun json(t: EbScriptureText): String = JSONObject().apply {
            put("text", t.text)
            put("spans", JSONArray(t.spans.map { span ->
                JSONObject().put("start", span.start).put("length", span.length).put("kind", span.attribute.kindName).apply {
                    when (val a = span.attribute) {
                        is Attribute.Block -> put("role", a.role.name)
                        is Attribute.VerseNumber -> put("verse", a.verse)
                        is Attribute.Strongs -> put("number", a.number.json())
                        is Attribute.Morph -> put("code", a.code.json())
                        is Attribute.Word -> put("lexical", a.data.json())
                        is Attribute.Footnote -> put("id", a.id)
                        is Attribute.Link -> put("target", a.target)
                        is Attribute.Ruby -> put("gloss", a.gloss)
                        else -> {}
                    }
                }
            }))
            put("verses", JSONArray(t.verses.map {
                JSONObject().put("verse", it.verse).put("start", it.start).put("length", it.length).putOpt("lastVerse", it.lastVerse)
                    .putOpt("label", it.label)
            }))
            put("notes", JSONArray(t.notes.map {
                JSONObject().put("id", it.id).put("text", it.text).put("references", JSONArray(it.references))
                    .put("kind", if (it.kind == Note.Kind.CROSS_REFERENCE) "crossReference" else "footnote")
            }))
            put("words", JSONArray(t.words.map {
                JSONObject().put("verse", it.verse).put("index", it.index).put("start", it.start).put("length", it.length)
            }))
            t.identity?.let { put("identity", it.json()) }
        }.toString()
    }
}

/** The chapter a text is: the [work] ("KJV"), the [versification] its verse numbers follow ("KJV", "LXX": the same chapter
 *  holds other verses under another, so saved data carries it), the OSIS [book] ("Gen"), and the [chapter] (null for what is
 *  not a chapter, an introduction). */
data class EbPassageIdentity(val work: String, val versification: String, val book: String, val chapter: Int?) {
    internal fun json(): JSONObject =
        JSONObject().put("work", work).put("versification", versification).put("book", book).putOpt("chapter", chapter)

    internal companion object {
        fun of(o: JSONObject) = EbPassageIdentity(o.getString("work"), o.getString("versification"), o.getString("book"),
            if (o.isNull("chapter")) null else o.getInt("chapter"))
    }
}

/** A durable name for one word, which saved highlights, notes and selections use: it does not depend on the options, the
 *  font or offsets. [index] is the word's place in the verse, from 0. */
data class EbWordReference(val passage: EbPassageIdentity, val verse: Int, val index: Int) {
    /** The verse as an OSIS reference, "Gen.1.1"; null without a chapter. */
    val osisVerse: String? get() = passage.chapter?.let { "${passage.book}.$it.$verse" }
}

/** A Strong's number: G3056, H7225, H1234a. [language] is null when the source gives bare digits, which may be either;
 *  [number] has no leading zeros; [suffix] is the letter some lexicons add for a sense of the number ("a" in H1234a). */
class EbStrongsNumber(val language: Language?, val number: Int, suffix: String? = null) {
    val suffix: String? = suffix?.takeIf { it.isNotEmpty() }

    enum class Language { GREEK, HEBREW }

    /** "H7225", "G3056", "3056" (no language), "H1234a": for showing. */
    val display: String
        get() = (when (language) { Language.HEBREW -> "H"; Language.GREEK -> "G"; null -> "" }) + number + (suffix ?: "")

    /** "strong:H7225", as OSIS writes it (without leading zeros): what [EbLibrary.lexicon] takes. */
    val token: String get() = "strong:$display"

    override fun equals(other: Any?): Boolean =
        other is EbStrongsNumber && language == other.language && number == other.number && suffix == other.suffix

    override fun hashCode(): Int = listOf(language, number, suffix).hashCode()

    override fun toString(): String = display

    internal fun json(): JSONObject = JSONObject().apply {
        language?.let { put("language", if (it == Language.HEBREW) "hebrew" else "greek") }
        put("number", number)
        putOpt("suffix", suffix)
    }

    internal companion object {
        fun of(o: JSONObject) = EbStrongsNumber(
            when (o.text("language")) { "hebrew" -> Language.HEBREW; "greek" -> Language.GREEK; else -> null },
            o.getInt("number"), o.text("suffix"))
    }
}

/** A morphology code and its [scheme]: [code] "N-NSF", "HVqp3ms", "8799", "Ncmsa"; [language] where the code names it, as the
 *  source writes it ("He" in `He,Ncmsa`, "H" in `TH8799`). */
class EbMorphologyCode(val scheme: Scheme, val code: String, language: String? = null) {
    val language: String? = language?.takeIf { it.isNotEmpty() }

    /** A scheme, by the name the sources write before the colon ("robinson", "strongMorph"). */
    sealed class Scheme(val name: String) {
        /** Robinson's Greek codes (`robinson:N-NSF`). */
        data object Robinson : Scheme("robinson")
        /** The Open Scriptures Hebrew morphology (`oshm:HVqp3ms`). */
        data object Oshm : Scheme("oshm")
        /** Packard's Greek codes. */
        data object Packard : Scheme("packard")
        /** Strong's tense numbers (`strongMorph:TH8799`): the code is the number, the language its letter. */
        data object StrongsMorph : Scheme("strongMorph")
        /** unfoldingWord's codes, as eBible.org's USFM writes them with no scheme (`He,Ncmsa`). */
        data object UnfoldingWord : Scheme("unfoldingWord")
        /** Any other scheme, by its name as written; "" when the source names none. */
        class Other(name: String) : Scheme(name) {
            override fun equals(other: Any?): Boolean = other is Other && name == other.name
            override fun hashCode(): Int = name.hashCode()
            override fun toString(): String = "Other($name)"
        }

        companion object {
            /** The scheme a name stands for, ignoring case. */
            fun named(name: String): Scheme = when (name.lowercase()) {
                "robinson" -> Robinson
                "oshm" -> Oshm
                "packard" -> Packard
                "strongmorph" -> StrongsMorph
                "unfoldingword" -> UnfoldingWord
                else -> Other(name)
            }
        }
    }

    /** The code as the sources write it: "robinson:N-NSF", "strongMorph:TH8799", "He,Ncmsa", or the bare code for no scheme:
     *  what [EbLibrary.lexicon] takes. */
    val token: String
        get() = when (scheme) {
            Scheme.StrongsMorph -> language?.let { "strongMorph:T$it$code" } ?: "strongMorph:$code"
            Scheme.UnfoldingWord -> language?.let { "$it,$code" } ?: code
            is Scheme.Other -> if (scheme.name.isEmpty()) code else "${scheme.name}:$code"
            else -> "${scheme.name}:$code"
        }

    override fun equals(other: Any?): Boolean =
        other is EbMorphologyCode && scheme == other.scheme && code == other.code && language == other.language

    override fun hashCode(): Int = listOf(scheme, code, language).hashCode()

    override fun toString(): String = token

    internal fun json(): JSONObject = JSONObject().put("scheme", scheme.name).put("code", code).putOpt("language", language)

    internal companion object {
        fun of(o: JSONObject) = EbMorphologyCode(Scheme.named(o.text("scheme") ?: ""), o.getString("code"), o.text("language"))
    }
}

/** What a word carries: its Strong's numbers and morphology codes, and the lemma tokens neither covers, kept as they came
 *  (`lemma.TR:και`). */
data class EbLexicalData(
    val strongs: List<EbStrongsNumber> = emptyList(),
    val morphology: List<EbMorphologyCode> = emptyList(),
    val unrecognised: List<String> = emptyList(),
) {
    val isEmpty: Boolean get() = strongs.isEmpty() && morphology.isEmpty() && unrecognised.isEmpty()

    /** The lemma tokens, Strong's numbers first: "strong:H7225 lemma.TR:και"; null when there are none. */
    val lemmaText: String? get() = (strongs.map { it.token } + unrecognised).takeIf { it.isNotEmpty() }?.joinToString(" ")

    /** The morphology tokens: "robinson:N-NSF"; null when there are none. */
    val morphText: String? get() = morphology.takeIf { it.isNotEmpty() }?.joinToString(" ") { it.token }

    internal fun json(): JSONObject = JSONObject().apply {
        if (strongs.isNotEmpty()) put("strongs", JSONArray(strongs.map { it.json() }))
        if (morphology.isNotEmpty()) put("morphology", JSONArray(morphology.map { it.json() }))
        if (unrecognised.isNotEmpty()) put("unrecognised", JSONArray(unrecognised))
    }

    internal companion object {
        fun of(o: JSONObject) = EbLexicalData(o.optJSONArray("strongs").objects().map(EbStrongsNumber::of),
            o.optJSONArray("morphology").objects().map(EbMorphologyCode::of), o.optJSONArray("unrecognised").strings())
    }
}
