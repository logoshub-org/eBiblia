// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Texts parsed and presented for the reader: a chapter, a dictionary's entry, what a commentary says on a verse, a verse
// quoted on its own, each an `EbScriptureText`. Also a USFM Bible's books, versification and features.

import Foundation

/// The reader's options for a text: what to show, and which marks to keep. A module's accents and points are taken out only
/// when its conf declares the filter and the option to keep them is off; a USFM Bible's as chosen.
public struct EbTextOptions: OptionSet, Hashable, Sendable {
	public let rawValue: UInt32
	public init(rawValue: UInt32) { self.rawValue = rawValue }

	public static let headings = EbTextOptions(rawValue: UInt32(EB_OPTION_HEADINGS))
	public static let footnotes = EbTextOptions(rawValue: UInt32(EB_OPTION_FOOTNOTES))
	public static let crossReferences = EbTextOptions(rawValue: UInt32(EB_OPTION_CROSS_REFERENCES))
	public static let strongs = EbTextOptions(rawValue: UInt32(EB_OPTION_STRONGS))
	public static let morphology = EbTextOptions(rawValue: UInt32(EB_OPTION_MORPHOLOGY))
	public static let redLetter = EbTextOptions(rawValue: UInt32(EB_OPTION_RED_LETTER))
	public static let versePerLine = EbTextOptions(rawValue: UInt32(EB_OPTION_VERSE_PER_LINE))
	/// Keep Greek accents.
	public static let greekAccents = EbTextOptions(rawValue: UInt32(EB_OPTION_GREEK_ACCENTS))
	/// Keep Hebrew vowel points.
	public static let hebrewPoints = EbTextOptions(rawValue: UInt32(EB_OPTION_HEBREW_POINTS))
	/// Keep Hebrew cantillation.
	public static let cantillation = EbTextOptions(rawValue: UInt32(EB_OPTION_CANTILLATION))
}

/// A USFM Bible as eBiblia reads it: its book files, its versification, and what its text carries.
public struct EbUsfmBibleInfo: Equatable, Decodable, Sendable {
	public struct BookFile: Equatable, Decodable, Sendable {
		/// The USFM code ("GEN").
		public var code: String
		public var osis: String
		/// In English: SWORD's name, or USFM's for a book SWORD does not have.
		public var name: String
		/// The book's own titles: `\toc2` (else `\h`), `\toc1`, `\toc3`.
		public var shortName: String?
		public var longName: String?
		public var abbreviation: String?
		public var newTestament: Bool
		/// Each chapter's last verse, the first chapter first; 0 for a chapter the book does not have.
		public var versesPerChapter: [Int]
		/// The chapters in the file's order.
		public var chapters: [Int]
	}

	public struct Features: Equatable, Decodable, Sendable {
		public var headings: Bool
		public var footnotes: Bool
		public var crossReferences: Bool
		public var redLetter: Bool
		public var strongs: Bool
		public var morphology: Bool
	}

	/// Its folder's name.
	public var name: String
	/// The versification it follows ("NRSV", one of `EbVersification.systems`), as an `EbModuleInfo` names a module's: the one
	/// its record chooses, else the nearest to its books. Its books, chapters and verses are its own, below.
	public var versification: String
	/// Its books as its files hold them, in their order.
	public var books: [BookFile]
	public var features: Features
}

extension EbLibrary {

	// MARK: Texts for the reader

	/// A chapter of a Bible or commentary (a SWORD module's, or a USFM Bible's by its name), parsed and presented for `options`: its introduction first, an empty or repeated entry left out, a commentary's verse numbers each on a line of
	/// its own; its identity the work, its versification, the book and the chapter. `book` is an OSIS id ("Ps"). Nil when there is
	/// no such module, Bible, book or chapter, or the module is locked or in TEI.
	public func text(forModule name: String, book: String, chapter: Int, options: EbTextOptions) -> EbScriptureText? {
		Self.read { eb_library_text(handle, name, book, Int32(clamping: chapter), options.rawValue, $0) }
	}

	/// A chapter by a reference ("Genesis 1", "1. Mose 1"), read as `rawChapter(forModule:reference:)` reads it (in the module's
	/// versification, with the book names of `EbVersification.locale` and English ones), as `text(forModule:book:chapter:options:)` gives
	/// it.
	public func text(forModule name: String, reference: String, options: EbTextOptions) -> EbScriptureText? {
		guard let place = verse(of: reference, module: name) else { return nil }
		return text(forModule: name, book: place.book, chapter: place.chapter, options: options)
	}

	/// A dictionary's (or devotional's) entry, found as `entry(forModule:key:)` finds it, as the study pages show it; nil when
	/// there is none.
	public func entryText(forModule name: String, key: String, options: EbTextOptions = []) -> EbScriptureText? {
		Self.read { eb_library_entry_text(handle, name, key, options.rawValue, $0) }
	}

	/// What a commentary says on one verse, as the study pages show it; nil when the module says nothing on it (or there is no
	/// such module or verse).
	public func commentaryText(forModule name: String, book: String, chapter: Int, verse: Int, options: EbTextOptions = []) -> EbScriptureText? {
		Self.read {
			eb_library_commentary_text(handle, name, book, Int32(clamping: chapter), Int32(clamping: verse), options.rawValue, $0)
		}
	}

	/// What a commentary says on one verse of a chapter named by a reference ("Genesis 1"), as
	/// `commentaryText(forModule:book:chapter:verse:options:)` gives it.
	public func commentaryText(forModule name: String, reference: String, verse: Int, options: EbTextOptions = []) -> EbScriptureText? {
		guard let place = self.verse(of: reference, module: name) else { return nil }
		return commentaryText(forModule: name, book: place.book, chapter: place.chapter, verse: verse, options: options)
	}

	/// One verse with no number or heading around it (to quote it); nil when the module has no text for it.
	public func verseText(forModule name: String, book: String, chapter: Int, verse: Int, options: EbTextOptions) -> EbScriptureText? {
		Self.read {
			eb_library_verse_text(handle, name, book, Int32(clamping: chapter), Int32(clamping: verse), options.rawValue, $0)
		}
	}

	/// One verse by a reference ("John 3:16"), as `verseText(forModule:book:chapter:verse:options:)` gives it.
	public func verseText(forModule name: String, reference: String, options: EbTextOptions) -> EbScriptureText? {
		guard let place = verse(of: reference, module: name) else { return nil }
		return verseText(forModule: name, book: place.book, chapter: place.chapter, verse: place.verse, options: options)
	}

	/// A text call's encoded text, read; nil when the call fails.
	private static func read(_ body: (UnsafeMutablePointer<eb_buffer>) -> Int32) -> EbScriptureText? {
		guard let data = try? EbCall.json(body) else { return nil }
		return try? EbScriptureText(encoded: data)
	}

	/// A USFM Bible's book files, versification and features; nil when there is no such Bible. The first call for a Bible reads
	/// its files.
	public func usfmBible(named name: String) -> EbUsfmBibleInfo? {
		try? EbCall.decode(EbUsfmBibleInfo.self) { eb_library_usfm_bible(handle, name, $0) }
	}

}
