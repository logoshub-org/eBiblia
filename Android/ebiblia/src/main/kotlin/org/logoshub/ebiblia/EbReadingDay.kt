// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

/**
 * Where the reader is in a reading plan's day: its [chapters] ([EbLibrary.readingChapters]), the one shown, and which have been
 * read to their end. The day can be ticked once the end of its last chapter has been reached. Kept by the app while the day is
 * read; nothing of it is saved. Made with [of].
 */
class EbReadingDay private constructor(val chapters: List<EbWorkChapter>) {

    /** The position of the chapter shown. */
    var index = 0
        private set

    private val reachedPositions = mutableSetOf<Int>()

    /** The positions of the chapters read to their end. */
    val reached: Set<Int> get() = reachedPositions.toSet()

    /** The chapter shown. */
    val current: EbWorkChapter get() = chapters[index]
    val canGoNext: Boolean get() = index < chapters.size - 1
    val canGoPrevious: Boolean get() = index > 0

    /** Moves to the next chapter and gives it; null at the last. */
    fun moveToNext(): EbWorkChapter? {
        if (!canGoNext) return null
        index += 1
        return current
    }

    /** Moves to the chapter before and gives it; null at the first. */
    fun moveToPrevious(): EbWorkChapter? {
        if (!canGoPrevious) return null
        index -= 1
        return current
    }

    /** Moves to a chapter of the day by its position and gives it; null when there is no such position. */
    fun moveTo(position: Int): EbWorkChapter? {
        if (position !in chapters.indices) return null
        index = position
        return current
    }

    /** Where a chapter (its [book] by OSIS id) is among the day's: a link in the day's entry starts the reading there. Null when it
     *  is not one of them. */
    fun position(book: String, chapter: Int): Int? =
        chapters.indexOfFirst { it.book == book && it.chapter == chapter }.takeIf { it >= 0 }

    /** Whether a chapter is one of the day's. The reader going to any other has left the day; the day's place is not moved by
     *  asking. */
    fun includes(book: String, chapter: Int): Boolean = position(book, chapter) != null

    /** The end of the chapter shown has been reached. True the first time for that chapter. */
    fun currentChapterEndReached(): Boolean = reachedPositions.add(index)

    fun hasReachedEnd(position: Int): Boolean = position in reachedPositions

    /** Whether the day can be ticked: the end of its last chapter has been reached. */
    val canComplete: Boolean get() = (chapters.size - 1) in reachedPositions

    companion object {
        /** A day of chapters to read, at its first; null when there are none. */
        fun of(chapters: List<EbWorkChapter>): EbReadingDay? = if (chapters.isEmpty()) null else EbReadingDay(chapters.toList())
    }
}
