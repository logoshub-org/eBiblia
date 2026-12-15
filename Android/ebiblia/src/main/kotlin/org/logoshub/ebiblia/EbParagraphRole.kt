// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

/** What a paragraph is, named after USFM 3's paragraph markers (USFM 3.0.11), so each platform's styler can be a table and any
 *  source format maps onto one vocabulary. An ordinary prose paragraph (`\p`) has no role (no span). A numbered marker's role
 *  always carries its number (`\s` is `s1`). The entries are named as the markers are ([name]), which is stable for storage
 *  (the text's JSON, a saved style sheet).
 *
 *  [isCanonical]: Bible text, as opposed to editorial additions; only canonical text has word anchors and can be highlighted
 *  or selected for copying. [isHeading]: a title-like role, set apart from the text around it and never the place for a
 *  verse number. */
@Suppress("EnumEntryName")
enum class EbParagraphRole(val isCanonical: Boolean, val isHeading: Boolean) {
    // Titles and headings
    /** Book title, levels 1 to 4 (OSIS `<title type="main">` is `mt1`). */
    mt1(false, true),
    mt2(false, true),
    mt3(false, true),
    mt4(false, true),
    /** A book title at the book's end, levels 1 and 2. */
    mte1(false, true),
    mte2(false, true),
    /** Chapter label (`<title type="chapter">`). */
    cl(false, true),
    /** Chapter description. */
    cd(false, true),
    /** Major section heading, levels 1 to 3 (a title in a `majorSection` div is `ms1`). */
    ms1(false, true),
    ms2(false, true),
    ms3(false, true),
    /** Major section reference range (`<title type="scope">`). */
    mr(false, true),
    /** Section heading, levels 1 to 4 (a title in a `subSection` div is `s2`). */
    s1(false, true),
    s2(false, true),
    s3(false, true),
    s4(false, true),
    /** Section reference range. */
    sr(false, true),
    /** Parallel passage references (`<title type="parallel">`). */
    r(false, true),
    /** Descriptive title, e.g. a Psalm superscription (`<title type="psalm">`). Canonical text. */
    d(true, true),
    /** Speaker identification (`<speaker>`). */
    sp(false, true),
    /** Acrostic heading, e.g. the Hebrew letters in Psalm 119. */
    qa(false, true),

    // Paragraphs (an ordinary paragraph, `\p`, has no role)
    /** A paragraph with no first-line indent: text going on after poetry or a quotation. */
    m(true, false),
    /** An indented paragraph, levels 1 to 3. */
    pi1(true, false),
    pi2(true, false),
    pi3(true, false),
    /** An indented paragraph with no first-line indent. */
    mi(true, false),
    /** A centred paragraph (an inscription). */
    pc(true, false),
    /** A right-aligned paragraph (a refrain). */
    pr(true, false),
    /** A letter's opening. */
    po(true, false),
    /** A letter's closing. */
    cls(true, false),
    /** Embedded text: its opening, a paragraph, its closing, a refrain. */
    pmo(true, false),
    pm(true, false),
    pmc(true, false),
    pmr(true, false),
    /** A paragraph with a hanging indent, levels 1 to 3. */
    ph1(true, false),
    ph2(true, false),
    ph3(true, false),
    /** A liturgical note. */
    lit(true, false),

    // Poetry
    /** Poetry lines by indent level (`<l level="1…4">`). */
    q1(true, false),
    q2(true, false),
    q3(true, false),
    q4(true, false),
    /** A centred poetry line. */
    qc(true, false),
    /** A right-aligned poetic aside: Selah (`<l type="selah">`). */
    qr(true, false),
    /** Embedded poetry, levels 1 to 3. */
    qm1(true, false),
    qm2(true, false),
    qm3(true, false),
    /** A Hebrew note at a psalm's end. */
    qd(true, false),

    // Lists
    /** List items by nesting depth, 1 to 4 (`<item>`). */
    li1(true, false),
    li2(true, false),
    li3(true, false),
    li4(true, false),
    /** Items of a list in embedded text, levels 1 to 4. */
    lim1(true, false),
    lim2(true, false),
    lim3(true, false),
    lim4(true, false),
    /** A list's header. */
    lh(true, false),
    /** A list's footer. */
    lf(true, false),

    // Introductions
    /** An introduction's major title, levels 1 to 4. */
    imt1(false, true),
    imt2(false, true),
    imt3(false, true),
    imt4(false, true),
    /** An introduction's ending title, levels 1 and 2. */
    imte1(false, true),
    imte2(false, true),
    /** An introduction's section heading, levels 1 and 2. */
    is1(false, true),
    is2(false, true),
    /** An introduction outline's title. */
    iot(false, true),
    /** Outline entries by level, 1 to 4 (`<div type="outline">` is `io1`). */
    io1(false, false),
    io2(false, false),
    io3(false, false),
    io4(false, false),
    /** Introduction paragraph (`<div type="introduction">`). */
    ip(false, false),
    /** An indented introduction paragraph. */
    ipi(false, false),
    /** An introduction paragraph with no first-line indent. */
    im(false, false),
    /** An indented introduction paragraph with no first-line indent. */
    imi(false, false),
    /** A quotation in an introduction. */
    ipq(false, false),
    /** A quotation in an introduction, with no first-line indent. */
    imq(false, false),
    /** A right-aligned introduction paragraph (a quotation's reference). */
    ipr(false, false),
    /** Poetry in an introduction, levels 1 to 3. */
    iq1(false, false),
    iq2(false, false),
    iq3(false, false),
    /** A list in an introduction, levels 1 and 2. */
    ili1(false, false),
    ili2(false, false),
    /** Explanatory or bridge text in an introduction. */
    iex(false, false);

    companion object {
        /** The role a name stands for: a role's [name], or one of the names roles had before ScriptureViewer 0.5.0 (`mt`, `ms`,
         *  `io`, now numbered); null for a name that is not a role. */
        fun named(name: String): EbParagraphRole? = when (name) {
            "mt" -> mt1
            "ms" -> ms1
            "io" -> io1
            else -> entries.firstOrNull { it.name == name }
        }
    }
}
