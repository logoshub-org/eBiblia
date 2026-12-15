// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

import org.json.JSONObject

// What the text's rules give: a tap's target, text as copied, highlights and what they paint, a detail pane's sections. The
// rules are the library's (crates/ebtext), called over a text's encoded bytes ([EbScriptureText]'s methods).

/** What a tap is on, by [rawValue]. A host may add its own. */
@JvmInline
value class EbTapKind(val rawValue: String) {
    companion object {
        /** A Strong's number marker: the key is its display ("H7225"). */
        val STRONGS = EbTapKind("strongs")
        /** A morphology marker: the key is its token ("robinson:N-NSF"). */
        val MORPH = EbTapKind("morph")
        /** A footnote's marker: the key is its id; the note's "text" and "references" are in the attributes. */
        val FOOTNOTE = EbTapKind("footnote")
        /** A cross-reference's marker, as [FOOTNOTE]. */
        val CROSS_REFERENCE = EbTapKind("crossReference")
        /** A link to a passage: the key is the reference. */
        val SCRIPTURE = EbTapKind("scripture")
        /** A link to an entry of another work: "work" and "entry" in the attributes. */
        val ENTRY = EbTapKind("entry")
        /** A verse number: the key is the verse. */
        val VERSE = EbTapKind("verse")
        /** A word with lexical data of its own ([EbTapTarget.lexicalData]; as text, "lemma" and "morph" in the attributes). */
        val WORD = EbTapKind("word")
        /** Any other link: the key is the target as written. */
        val LINK = EbTapKind("link")
    }
}

/** Where in the text a tap fell: the UTF-16 [offset], the [verse] and the word ([wordIndex], its index in the verse) it lies
 *  in when the text has them, and the chapter the text is ([passage]) when it says. */
data class EbTapContext(val offset: Int, val verse: Int? = null, val wordIndex: Int? = null, val passage: EbPassageIdentity? = null) {
    /** The durable name of the word tapped. */
    val wordReference: EbWordReference?
        get() = if (passage != null && verse != null && wordIndex != null) EbWordReference(passage, verse, wordIndex) else null

    internal fun json(): JSONObject = JSONObject().put("offset", offset).putOpt("verse", verse).putOpt("wordIndex", wordIndex)
        .putOpt("passage", passage?.json())

    internal companion object {
        fun of(o: JSONObject) = EbTapContext(o.getInt("offset"), o.number("verse"), o.number("wordIndex"),
            o.optJSONObject("passage")?.let(EbPassageIdentity::of))
    }
}

/** What a tap landed on. [attributes]: everything else the text said: a link's "work" and "entry", a note's "text" and
 *  "references"; a Strong's number's "language" ("Greek", "Hebrew"), a code's "scheme", "code" and "language", a word's
 *  "lemma" and "morph". [strongs], [morphology] and [lexicalData]: the value a strongs, morph or word target is about. */
data class EbTapTarget(
    val kind: EbTapKind,
    val key: String,
    val attributes: Map<String, String> = emptyMap(),
    val context: EbTapContext,
    val strongs: EbStrongsNumber? = null,
    val morphology: EbMorphologyCode? = null,
    val lexicalData: EbLexicalData? = null,
) {
    /** The target as JSON, the form [of] and the library read. */
    internal fun json(): JSONObject = JSONObject().put("kind", kind.rawValue).put("key", key).put("attributes", JSONObject(attributes))
        .put("context", context.json()).putOpt("strongs", strongs?.json()).putOpt("morphology", morphology?.json())
        .putOpt("lexicalData", lexicalData?.json())

    internal companion object {
        fun of(o: JSONObject): EbTapTarget {
            val attributes = o.optJSONObject("attributes")
            return EbTapTarget(EbTapKind(o.getString("kind")), o.getString("key"),
                attributes?.keys()?.asSequence()?.associateWith { attributes.getString(it) } ?: emptyMap(),
                EbTapContext.of(o.getJSONObject("context")), o.optJSONObject("strongs")?.let(EbStrongsNumber::of),
                o.optJSONObject("morphology")?.let(EbMorphologyCode::of), o.optJSONObject("lexicalData")?.let(EbLexicalData::of))
        }
    }
}

/** Text as copied: [verses], the verses it touches (null for a text with none); [takesInVerseNumber], whether it takes in a
 *  verse number, so that the copy starts at a verse rather than inside one. */
data class EbCopiedText(val text: String, val verses: IntRange?, val takesInVerseNumber: Boolean = false) {
    internal companion object {
        fun of(o: JSONObject) = EbCopiedText(o.getString("text"),
            o.optJSONObject("verses")?.let { it.getInt("first")..maxOf(it.getInt("first"), it.getInt("last")) },
            o.getBoolean("takesInVerseNumber"))
    }
}

/** How a highlight looks, by purpose ([name]: "search", "bookmark", or a host's own): the theme chooses the colour, or a
 *  bookmark's own [colour] ("#RRGGBB"). */
data class EbHighlightStyle(val name: String, val colour: String? = null) {
    internal fun json(): JSONObject = JSONObject().put("name", name).put("colour", colour ?: JSONObject.NULL)

    companion object {
        /** A search's hits. */
        val SEARCH = EbHighlightStyle("search")

        /** A bookmark's verses, in its colour. */
        fun bookmark(colour: String?) = EbHighlightStyle("bookmark", colour)

        internal fun of(o: JSONObject) = EbHighlightStyle(o.getString("name"), o.text("colour"))
    }
}

/** Something to highlight: a whole verse, or a UTF-16 range. */
data class EbHighlight(val target: Target, val style: EbHighlightStyle) {
    sealed interface Target {
        data class Verse(val verse: Int) : Target
        data class Range(val start: Int, val length: Int) : Target
    }

    internal fun json(): JSONObject = JSONObject().put("style", style.json()).apply {
        when (target) {
            is Target.Verse -> put("verse", target.verse)
            is Target.Range -> put("start", target.start).put("length", target.length)
        }
    }
}

/** A highlight resolved to the range it paints. */
data class EbResolvedHighlight(val start: Int, val length: Int, val style: EbHighlightStyle) {
    internal companion object {
        fun of(o: JSONObject) = EbResolvedHighlight(o.getInt("start"), o.getInt("length"), EbHighlightStyle.of(o.getJSONObject("style")))
    }
}

/** Something to show beside the text: one or more sections, each a text. */
data class EbDetailContent(val title: String, val sections: List<Section>) {
    constructor(title: String, text: EbScriptureText) : this(title, listOf(Section(text = text)))

    data class Section(val title: String? = null, val text: EbScriptureText)

    /** The sections as one text, for a view that shows one: each title that is not empty a bold line above its text, a blank
     *  line between sections. Notes are named "d1", "d2" …; verses and words are left out, as the pane follows no verse. A
     *  section the library's model cannot hold is left out. */
    val combined: EbScriptureText
        get() {
            val parts = sections.mapNotNull { section -> section.text.bytes?.let { section.title to it } }
            return try {
                EbScriptureText.fromEncoded(EbNative.textCombined(parts.map { it.first }.toTypedArray(),
                    parts.map { it.second }.toTypedArray()))
            } catch (e: EbException) {
                EbScriptureText()
            }
        }
}

/** A whole number, or null when the key is missing or null. */
internal fun JSONObject.number(key: String): Int? = if (isNull(key)) null else getInt(key)
