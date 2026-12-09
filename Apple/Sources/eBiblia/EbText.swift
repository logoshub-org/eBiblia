// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// Texts parsed and presented for the reader: a chapter, a dictionary's entry, what a commentary says on a
// verse, a verse quoted on its own, each as encoded text: bytes ScriptureViewer's `ScriptureText(encoded:)` reads. eBiblia and
// ScriptureViewer do not depend on each other; the app passes the bytes from one to the other. Also a USFM Bible's books,
// versification and features, and Paratext's versifications.

import Foundation

/// The reader's options for a text: what to show, and which marks to keep (ScriptureViewer's `ScriptureDisplayOptions`). A
/// module's accents and points are taken out only when its conf declares the filter and the option to keep them is off; a USFM
/// Bible's as chosen.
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

/// A verse numbered by a Paratext versification: "ESG 4:17a" is book "EsthGr", chapter 4, verse 17, part "a".
public struct EbParatextVerse: Equatable, Decodable, Sendable {
	public var book: String
	public var chapter: Int
	public var verse: Int
	public var part: String?
}

/// A versification as Paratext writes one (SIL's six, or a USFM Bible's own): its books, and where its verses are in the
/// Original.
public struct EbParatextVersification: Equatable, Decodable, Sendable {
	public struct Book: Equatable, Decodable, Sendable {
		public var osis: String
		/// SWORD's English name ("I Samuel"), or Paratext's for a book SWORD lacks.
		public var name: String
		public var newTestament: Bool
		/// The verses in each chapter, first chapter first.
		public var versesPerChapter: [Int]
	}

	public struct Mapping: Equatable, Decodable, Sendable {
		public var here: EbParatextVerse
		public var original: EbParatextVerse
		public var count: Int
	}

	/// "English", "Original", or a `.vrs` file's own name.
	public var name: String
	public var books: [Book]
	public var mappings: [Mapping]
	public var excluded: [EbParatextVerse]
	/// For a USFM Bible's: where it came from, "chosen" (its record names it), "settings" or "vrsFile" (its folder declares it),
	/// "bestFit" (its text fits it best); nil for one of the six.
	public var source: String?
	/// The `.vrs` file's name, for "vrsFile".
	public var file: String?
}

/// A USFM Bible as eBiblia reads it: its book files, its versification, and what its text carries.
public struct EbUsfmBibleInfo: Equatable, Decodable, Sendable {
	public struct BookFile: Equatable, Decodable, Sendable {
		/// The USFM code ("GEN").
		public var code: String
		public var osis: String
		/// SWORD's English name.
		public var name: String
		/// The book's own titles: `\toc2` (else `\h`), `\toc1`, `\toc3`.
		public var shortName: String?
		public var longName: String?
		public var abbreviation: String?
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
	/// Its books as its files hold them, with a Paratext system's name and mappings.
	public var versification: EbParatextVersification
	/// Its book files, in Paratext's order.
	public var books: [BookFile]
	public var features: Features
}

extension EbLibrary {

	// MARK: Texts for the reader

	/// A chapter of a Bible or commentary (a SWORD module's, or a USFM Bible's by its name) as encoded text, parsed and presented
	/// for `options`: its introduction first, an empty or repeated entry left out, a commentary's verse numbers each on a line of
	/// its own; its identity the work, its versification, the book and the chapter. `book` is an OSIS id ("Ps"). Nil when there is
	/// no such module, Bible, book or chapter, or the module is locked or in TEI.
	public func text(forModule name: String, book: String, chapter: Int, options: EbTextOptions) -> Data? {
		try? EbCall.json { eb_library_text(handle, name, book, Int32(clamping: chapter), options.rawValue, $0) }
	}

	/// A chapter by a reference ("Genesis 1", "1. Mose 1"), read as `rawChapter(forModule:reference:)` reads it (in the module's
	/// versification, with the book names of `EbVersification.locale` and English ones), as `text(forModule:book:chapter:options:)` gives
	/// it.
	public func text(forModule name: String, reference: String, options: EbTextOptions) -> Data? {
		guard let place = place(of: reference, module: name) else { return nil }
		return text(forModule: name, book: place.book, chapter: place.chapter, options: options)
	}

	/// A dictionary's (or devotional's) entry, found as `entry(forModule:key:)` finds it, as the study pages show it, as encoded
	/// text; nil when there is none.
	public func entryText(forModule name: String, key: String, options: EbTextOptions = []) -> Data? {
		try? EbCall.json { eb_library_entry_text(handle, name, key, options.rawValue, $0) }
	}

	/// What a commentary says on one verse, as the study pages show it, as encoded text; nil when the module says nothing on it
	/// (or there is no such module or verse).
	public func commentaryText(forModule name: String, book: String, chapter: Int, verse: Int, options: EbTextOptions = []) -> Data? {
		try? EbCall.json {
			eb_library_commentary_text(handle, name, book, Int32(clamping: chapter), Int32(clamping: verse), options.rawValue, $0)
		}
	}

	/// What a commentary says on one verse of a chapter named by a reference ("Genesis 1"), as
	/// `commentaryText(forModule:book:chapter:verse:options:)` gives it.
	public func commentaryText(forModule name: String, reference: String, verse: Int, options: EbTextOptions = []) -> Data? {
		guard let place = place(of: reference, module: name) else { return nil }
		return commentaryText(forModule: name, book: place.book, chapter: place.chapter, verse: verse, options: options)
	}

	/// One verse with no number or heading around it (to quote it), as encoded text; nil when the module has no text for it.
	public func verseText(forModule name: String, book: String, chapter: Int, verse: Int, options: EbTextOptions) -> Data? {
		try? EbCall.json {
			eb_library_verse_text(handle, name, book, Int32(clamping: chapter), Int32(clamping: verse), options.rawValue, $0)
		}
	}

	/// One verse by a reference ("John 3:16"), as `verseText(forModule:book:chapter:verse:options:)` gives it.
	public func verseText(forModule name: String, reference: String, options: EbTextOptions) -> Data? {
		guard let place = place(of: reference, module: name) else { return nil }
		return verseText(forModule: name, book: place.book, chapter: place.chapter, verse: place.verse, options: options)
	}

	/// A USFM Bible's book files, versification and features; nil when there is no such Bible. The first call for a Bible reads
	/// its files.
	public func usfmBible(named name: String) -> EbUsfmBibleInfo? {
		try? EbCall.decode(EbUsfmBibleInfo.self) { eb_library_usfm_bible(handle, name, $0) }
	}

}
