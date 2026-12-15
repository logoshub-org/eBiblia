// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

import org.json.JSONObject

// How each part of a text looks, in neutral units (em, multiples, roles by name): plain values with no fonts, colours or
// platform types, which a host adjusts and the platform's styler realises. The classic sheet and the resolution of a text's
// paragraphs against a sheet are the library's (crates/ebtext/src/style.rs): the sheet crosses as JSON, once per text shown.

/** A style sheet: [blocks], each role's rules (a role not there is a plain [Block]); [lineHeight], as a multiple of the font's
 *  size; the raised runs ([verseNumber], [lexicalMarker] for Strong's and morphology markers, [footnoteMarker], and
 *  [superscript], raised text in the text itself, whose colour is the text's own); [smallScale], the size of small text;
 *  [divineNameScale], the size of the divine name's smaller capitals (LORD); [rubyScale], a ruby gloss's size, of its base's. */
data class EbStyleSheet(
    val blocks: Map<EbParagraphRole, Block>,
    val lineHeight: Double,
    val verseNumber: Superscript,
    val lexicalMarker: Superscript,
    val footnoteMarker: Superscript,
    val smallScale: Double,
    val divineNameScale: Double = 0.85,
    val superscript: Superscript = DEFAULT_SUPERSCRIPT,
    val rubyScale: Double = 0.5,
) {
    enum class Alignment { LEADING, CENTER, TRAILING }

    /** A colour by purpose; the platform's theme chooses the colour (and its night-mode one). */
    enum class ColorRole(internal val json: String) { TEXT("text"), MARKER("marker"), RED_LETTER("redLetter"), LINK("link") }

    /** How one paragraph role looks. Lengths are in em, so one sheet serves every font size: [firstLineIndent] and
     *  [wrapIndent] from the leading edge; [spaceBefore], dropped when the paragraph directly follows one of the same role;
     *  [spaceAfter] (between two paragraphs the gap is the larger of the first's space below and the second's above, not their
     *  sum). */
    data class Block(
        val sizeScale: Double = 1.0,
        val bold: Boolean = false,
        val italic: Boolean = false,
        val alignment: Alignment = Alignment.LEADING,
        val firstLineIndent: Double = 0.0,
        val wrapIndent: Double = 0.0,
        val spaceBefore: Double = 0.0,
        val spaceAfter: Double = 0.0,
    ) {
        internal fun json(): JSONObject = JSONObject().put("sizeScale", sizeScale).put("bold", bold).put("italic", italic)
            .put("alignment", alignment.name.lowercase()).put("firstLineIndent", firstLineIndent).put("wrapIndent", wrapIndent)
            .put("spaceBefore", spaceBefore).put("spaceAfter", spaceAfter)

        internal companion object {
            /** `spaceAfter` may be left out (a sheet saved before it was): 0. */
            fun of(o: JSONObject) = Block(o.getDouble("sizeScale"), o.getBoolean("bold"), o.getBoolean("italic"),
                Alignment.valueOf(o.getString("alignment").uppercase()), o.getDouble("firstLineIndent"), o.getDouble("wrapIndent"),
                o.getDouble("spaceBefore"), o.optDouble("spaceAfter", 0.0))
        }
    }

    /** A raised, smaller run: verse numbers, Strong's and morphology markers, footnote markers. [raise] is in em. */
    data class Superscript(val sizeScale: Double, val raise: Double, val italic: Boolean, val color: ColorRole) {
        internal fun json(): JSONObject =
            JSONObject().put("sizeScale", sizeScale).put("raise", raise).put("italic", italic).put("color", color.json)

        internal companion object {
            fun of(o: JSONObject) = Superscript(o.getDouble("sizeScale"), o.getDouble("raise"), o.getBoolean("italic"),
                ColorRole.entries.first { it.json == o.getString("color") })
        }
    }

    /** A role's rules. */
    fun block(role: EbParagraphRole): Block = blocks[role] ?: Block()

    /** The text's paragraphs with this sheet's rules, in order. Two paragraphs one directly after the other have one gap, the
     *  larger of the first's space below and the second's above, carried below the first; none when they have the same role. */
    fun resolveBlocks(text: EbScriptureText): List<EbResolvedBlock> {
        val bytes = text.bytes ?: return emptyList()
        val table = try {
            EbTable(EbNative.textBlocks(bytes, blocksArgument))
        } catch (e: EbException) {
            return emptyList()
        }
        // a double is two cells, its bits, the low 32 first
        fun double(row: Int, column: Int): Double = Double.fromBits(
            (table.cell(row, column).toLong() and 0xFFFF_FFFFL) or (table.cell(row, column + 1).toLong() shl 32))
        // the role's rules are this sheet's: the library resolved with it, or with the classic sheet, whose blocks it has
        return (0 until table.rows).mapNotNull { row ->
            EbParagraphRole.named(table.string(row, Eb.BLOCK_ROLE))?.let { role ->
                EbResolvedBlock(table.cell(row, Eb.BLOCK_START), table.cell(row, Eb.BLOCK_LENGTH), role, block(role),
                    double(row, Eb.BLOCK_SPACE_BEFORE), double(row, Eb.BLOCK_SPACE_AFTER))
            }
        }
    }

    /** What [resolveBlocks] sends the library, worked out once for the sheet: nothing when its blocks are the classic sheet's
     *  (the library then uses its own, with no JSON made or read; the resolution reads only the blocks), else its JSON. */
    private val blocksArgument: String? by lazy { if (blocks == classic.blocks) null else json() }

    /** The sheet as JSON, the form [fromJson] reads: roles keyed by their names. */
    fun json(): String = JSONObject().apply {
        put("blocks", JSONObject().apply { blocks.forEach { (role, block) -> put(role.name, block.json()) } })
        put("lineHeight", lineHeight)
        put("verseNumber", verseNumber.json())
        put("lexicalMarker", lexicalMarker.json())
        put("footnoteMarker", footnoteMarker.json())
        put("smallScale", smallScale)
        put("divineNameScale", divineNameScale)
        put("superscript", superscript.json())
        put("rubyScale", rubyScale)
    }.toString()

    companion object {
        /** Raised text's look when a sheet gives none: a verse number's size and raise. */
        val DEFAULT_SUPERSCRIPT = Superscript(0.7, 0.33, false, ColorRole.TEXT)

        /** PocketSword's look, the library's classic sheet (`eb_style_sheet_classic`). */
        val classic: EbStyleSheet by lazy { fromJson(String(EbNative.styleSheetClassic(), Charsets.UTF_8)) }

        /** A sheet from JSON, as [json] writes it. A role's name not known is ignored, so a newer sheet loads; a sheet saved
         *  before ScriptureViewer 0.5.0 names `mt`, `ms` and `io` (a numbered name, when both are there, wins). Throws
         *  [org.json.JSONException] for JSON that is not a sheet. */
        fun fromJson(json: String): EbStyleSheet {
            val o = JSONObject(json)
            val raw = o.getJSONObject("blocks")
            val blocks = HashMap<EbParagraphRole, Block>()
            for (key in raw.keys()) {
                val role = EbParagraphRole.named(key) ?: continue
                if (role.name == key || role !in blocks) blocks[role] = Block.of(raw.getJSONObject(key))
            }
            return EbStyleSheet(blocks, o.getDouble("lineHeight"), Superscript.of(o.getJSONObject("verseNumber")),
                Superscript.of(o.getJSONObject("lexicalMarker")), Superscript.of(o.getJSONObject("footnoteMarker")),
                o.getDouble("smallScale"), o.optDouble("divineNameScale", 0.85),
                o.optJSONObject("superscript")?.let(Superscript::of) ?: DEFAULT_SUPERSCRIPT, o.optDouble("rubyScale", 0.5))
        }
    }
}

/** One paragraph of a text with a sheet's rules applied: what a styler needs to make a paragraph style, nothing left to
 *  decide. [spaceBefore] and [spaceAfter] are after the rules for paragraphs that follow one another. */
data class EbResolvedBlock(
    val start: Int,
    val length: Int,
    val role: EbParagraphRole,
    val style: EbStyleSheet.Block,
    val spaceBefore: Double,
    val spaceAfter: Double = 0.0,
)
