// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

import java.text.Collator
import java.util.Locale
import org.json.JSONArray
import org.json.JSONObject

/** The languages of modules and Bibles, by their codes. The same calls as Swift's `EbLanguage`. */
object EbLanguage {
    /** The code in eBiblia's one spelling, the same for a SWORD module's and a USFM Bible's: "de" for "deu" or "ger", "sr-Latn"
     *  for "srp_latn". A code of no language known is given back as it is. */
    fun code(code: String): String = known(code).first

    /** The language's name for the reader: the system's in [locale] ("Deutsch" for a German reader), or eBiblia's English one for
     *  a language the system does not know; the code when neither knows it. */
    fun name(code: String, locale: Locale = Locale.getDefault()): String {
        val (known, english) = known(code)
        return systemName(known, locale) ?: english ?: known
    }

    /** The language's name in itself ("Deutsch", "Ελληνικά"), as the system has it; null when it does not. */
    fun ownName(code: String): String? {
        val known = known(code).first
        return systemName(known, Locale.forLanguageTag(known))
    }

    private fun known(code: String): Pair<String, String?> =
        try {
            val found = EbNative.language(code).json() as JSONObject
            found.getString("code") to found.text("name")
        } catch (e: EbException) {
            code to null
        }

    /** The system's name for a code; null when it does not know the language (it then gives the code, or nothing). */
    internal fun systemName(code: String, locale: Locale): String? {
        val named = Locale.forLanguageTag(code)
        val language = named.getDisplayLanguage(locale)
        if (language.isEmpty() || language.equals(named.language, ignoreCase = true)) return null
        return named.getDisplayName(locale)
    }
}

/** What there is in one language. */
data class EbLanguageGroup<Work>(
    /** As [EbLanguage.code] writes it ("de"). */
    val code: String,
    /** For the reader, as [EbLanguage.name]; for a language the system does not know, what the list itself calls it. */
    val name: String,
    /** In the language itself ("Deutsch"), null when nothing says. */
    val ownName: String?,
    val works: List<Work>,
) {
    internal companion object {
        /** The groups as the library gives them ([works] the key of each one's works), named for the reader of [locale], in the
         *  order of those names there. */
        fun <Work> list(json: JSONArray?, works: String, locale: Locale, work: (JSONObject) -> Work): List<EbLanguageGroup<Work>> {
            val groups = json.objects().map { o ->
                val code = o.getString("code")
                EbLanguageGroup(code, EbLanguage.systemName(code, locale) ?: o.getString("name"),
                    o.text("ownName") ?: EbLanguage.ownName(code), o.optJSONArray(works).objects().map(work))
            }
            val collator = Collator.getInstance(locale)
            return groups.sortedWith { a, b -> collator.compare(a.name, b.name).takeIf { it != 0 } ?: a.code.compareTo(b.code) }
        }
    }
}
