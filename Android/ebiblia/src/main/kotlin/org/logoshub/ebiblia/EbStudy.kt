// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

import org.json.JSONArray
import org.json.JSONObject

// The study resolver: what a tap leads to (a lexicon's entry, a note's words, a reference's verses, a dictionary's entry, a
// link to open), found by the library in the installed modules and Bibles ([EbLibrary.study]).

/** What the app gives the resolver with a tap. [bible]: the Bible the reader has open, references are read in it; [locale]: the
 *  locale references are named in ("de"), null for English; [lexicons]: the reader's choices; [searchLink]: whether a Strong's
 *  number's entry ends with a link that searches the Bible for it ("search://H7225"); [opensBible]: whether a reference is a
 *  link to open the Bible there (a reading plan's) rather than its verses; [words]: the app's own words for the messages. */
data class EbStudySettings(
    val bible: String? = null,
    val locale: String? = null,
    val lexicons: EbStudyLexicons = EbStudyLexicons(),
    val searchLink: Boolean = true,
    val opensBible: Boolean = false,
    val words: EbStudyWords = EbStudyWords(),
) {
    internal fun json(): String = JSONObject().putOpt("bible", bible).putOpt("locale", locale).put("lexicons", lexicons.json())
        .put("searchLink", searchLink).put("opensBible", opensBible).put("words", words.json()).toString()
}

/** The lexicons the reader chose for each kind, best first; the usual ones follow, then every other of the kind. */
data class EbStudyLexicons(
    val strongsGreek: List<String> = emptyList(),
    val strongsHebrew: List<String> = emptyList(),
    val morphologyGreek: List<String> = emptyList(),
    val morphologyHebrew: List<String> = emptyList(),
) {
    internal fun json(): JSONObject = JSONObject().put("strongsGreek", JSONArray(strongsGreek)).put("strongsHebrew", JSONArray(strongsHebrew))
        .put("morphologyGreek", JSONArray(morphologyGreek)).put("morphologyHebrew", JSONArray(morphologyHebrew))
}

/** The resolver's words in the app's language; each left null is in English. In [notIn] ("{entry} is not in {lexicons}."),
 *  "{entry}" and "{lexicons}" stand for the entry and the modules looked in; in [notInstalled] ("{module} is not installed."),
 *  "{module}" for the module. [findAllOccurrences] is the search link under a Strong's entry; [morphologyNotExplained] is for a
 *  code no kind of module explains (Strong's tense numbers). */
data class EbStudyWords(
    val findAllOccurrences: String? = null,
    val noGreekStrongsLexicon: String? = null,
    val noHebrewStrongsLexicon: String? = null,
    val noGreekMorphologyLexicon: String? = null,
    val noHebrewMorphologyLexicon: String? = null,
    val morphologyNotExplained: String? = null,
    val notIn: String? = null,
    val notInstalled: String? = null,
    val noCommentary: String? = null,
) {
    internal fun json(): JSONObject = JSONObject().putOpt("findAllOccurrences", findAllOccurrences)
        .putOpt("noGreekStrongsLexicon", noGreekStrongsLexicon).putOpt("noHebrewStrongsLexicon", noHebrewStrongsLexicon)
        .putOpt("noGreekMorphologyLexicon", noGreekMorphologyLexicon).putOpt("noHebrewMorphologyLexicon", noHebrewMorphologyLexicon)
        .putOpt("morphologyNotExplained", morphologyNotExplained).putOpt("notIn", notIn).putOpt("notInstalled", notInstalled)
        .putOpt("noCommentary", noCommentary)
}

/** What a tap leads to: a [text] to show under its [title], or a [link] to open ("bible:///John%203:16", "search://H7225", a web
 *  address). The text's links are taps of kind [EbTapKind.LINK], answered as any other tap. */
data class EbStudyAnswer(val title: String, val text: EbScriptureText?, val link: String?) {
    internal companion object {
        fun of(o: JSONObject) = EbStudyAnswer(o.optString("title"),
            o.optJSONObject("text")?.let { EbScriptureText.fromJson(it.toString()) }, o.text("link"))
    }
}
