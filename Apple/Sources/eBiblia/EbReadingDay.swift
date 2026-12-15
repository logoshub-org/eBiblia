// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

/// Where the reader is in a reading plan's day: its chapters (`EbLibrary.readingChapters(forPlan:key:bible:)`), the one shown, and
/// which have been read to their end. The day can be ticked once the end of its last chapter has been reached. A plain value,
/// kept by the app while the day is read; nothing of it is saved.
public struct EbReadingDay: Equatable {

	public let chapters: [EbWorkChapter]
	/// The position of the chapter shown.
	public private(set) var index = 0
	/// The positions of the chapters read to their end.
	public private(set) var reached: Set<Int> = []

	/// A day of chapters to read, at its first; nil when there are none.
	public init?(chapters: [EbWorkChapter]) {
		if chapters.isEmpty { return nil }
		self.chapters = chapters
	}

	/// The chapter shown.
	public var current: EbWorkChapter { chapters[index] }
	public var canGoNext: Bool { index < chapters.count - 1 }
	public var canGoPrevious: Bool { index > 0 }

	/// Moves to the next chapter and gives it; nil at the last.
	public mutating func moveToNext() -> EbWorkChapter? {
		if !canGoNext { return nil }
		index += 1
		return current
	}

	/// Moves to the chapter before and gives it; nil at the first.
	public mutating func moveToPrevious() -> EbWorkChapter? {
		if !canGoPrevious { return nil }
		index -= 1
		return current
	}

	/// Moves to a chapter of the day by its position and gives it; nil when there is no such position.
	public mutating func move(to position: Int) -> EbWorkChapter? {
		if !chapters.indices.contains(position) { return nil }
		index = position
		return current
	}

	/// Where a chapter (its book by OSIS id) is among the day's: a link in the day's entry starts the reading there. Nil when it is
	/// not one of them.
	public func position(ofBook book: String, chapter: Int) -> Int? {
		chapters.firstIndex { $0.book == book && $0.chapter == chapter }
	}

	/// Whether a chapter is one of the day's. The reader going to any other has left the day; the day's place is not moved by
	/// asking.
	public func includes(book: String, chapter: Int) -> Bool { position(ofBook: book, chapter: chapter) != nil }

	/// The end of the chapter shown has been reached. True the first time for that chapter.
	public mutating func currentChapterEndReached() -> Bool { reached.insert(index).inserted }

	public func hasReachedEnd(ofChapterAt position: Int) -> Bool { reached.contains(position) }

	/// Whether the day can be ticked: the end of its last chapter has been reached.
	public var canComplete: Bool { reached.contains(chapters.count - 1) }
}
