// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Versifications, book names and references, and the interface language they are written in, chosen once for the app.
// Not tied to a library; the same calls as Kotlin's EbVersification.

import Foundation

/// One book of a versification system.
public struct EbVersificationBook: Equatable {
	/// In the locale ("3 John", "Genèse").
	public var name: String
	/// "Gen".
	public var osis: String
	/// The verses in each chapter, first chapter first.
	public var versesPerChapter: [Int]
	public var newTestament: Bool
	public var abbreviation: String
	/// In English ("Genesis"), whatever the locale.
	public var englishName: String

	public var chapters: Int { versesPerChapter.count }

	/// `abbreviation` and `englishName` are the OSIS id and the name unless given.
	public init(name: String, osis: String, versesPerChapter: [Int], newTestament: Bool, abbreviation: String? = nil,
	            englishName: String? = nil) {
		self.name = name
		self.osis = osis
		self.versesPerChapter = versesPerChapter
		self.newTestament = newTestament
		self.abbreviation = abbreviation ?? osis
		self.englishName = englishName ?? name
	}
}

/// A verse a reference names.
public struct EbVerse: Equatable, Decodable {
	/// The OSIS id ("John").
	public var book: String
	public var chapter: Int
	public var verse: Int
	/// "John.3.16".
	public var osis: String
	/// The reference in the locale ("3 John 1:2").
	public var text: String
	/// In English, whatever the locale.
	public var englishText: String
}

/// What a reference names (`EbVersification.reference(_:)`).
public struct EbReference: Equatable, Decodable {
	/// The book's OSIS id ("3John").
	public var book: String
	/// The book in the locale ("3 John").
	public var name: String
	/// In English, whatever the locale.
	public var englishName: String
	/// Nil for a book alone ("Jude").
	public var chapter: Int?
	public var verse: Int?
	/// The last of several verses ("John 3:16-18").
	public var lastVerse: Int?
}

/// A chapter of a work: one stepped to (`EbLibrary.step`), or one a reference or a reading plan names.
public struct EbWorkChapter: Equatable, Decodable {
	/// The OSIS id ("3John").
	public var book: String
	public var chapter: Int
	/// Its last verse: where stepping back into it starts.
	public var lastVerse: Int
	/// Its reference in the locale ("3 John 1").
	public var text: String
	/// In English, whatever the locale.
	public var englishText: String

	/// A chapter as the library gives it, made elsewhere (a reading day's chapters kept by the app, or a test's).
	public init(book: String, chapter: Int, lastVerse: Int, text: String, englishText: String) {
		self.book = book
		self.chapter = chapter
		self.lastVerse = lastVerse
		self.text = text
		self.englishText = englishText
	}
}

/// A locale eBiblia has book names for.
public struct EbLocale: Equatable {
	/// "de", "pt_BR".
	public var name: String
	public var description: String
}

/// Versification systems, book names and references, in the interface language chosen once with `chooseLocale`. Not tied to a
/// library. A book has one name in a language, the one shown ("3 John" for SWORD's "III John"); SWORD's spelling is understood
/// wherever a name is given.
public enum EbVersification {

	private static let state = NSLock()
	nonisolated(unsafe) private static var chosenLocale: String?
	nonisolated(unsafe) private static var booksBySystem: [String: [EbVersificationBook]] = [:]

	/// The locale book names and references are read and written in (nil: English): the interface language, chosen with
	/// `chooseLocale`. Reading a chapter by its reference, a search's keys and the versification's book names follow it.
	public static var locale: String? {
		get { state.lock(); defer { state.unlock() }; return chosenLocale }
		set { state.lock(); defer { state.unlock() }; chosenLocale = newValue }
	}

	/// Chooses the locale for the reader's preferred languages, the first preferred first: the first eBiblia has, by its
	/// whole name or a shorter form; English when none. Its name.
	@discardableResult
	public static func chooseLocale(preferredLanguages: [String] = Locale.preferredLanguages) -> String {
		let preferred = (try? JSONSerialization.data(withJSONObject: preferredLanguages)).map { String(decoding: $0, as: UTF8.self) } ?? "[]"
		let chosen = (try? EbCall.object { eb_locale_choose(preferred, $0) }) as? [String: Any]
		let name = chosen?["name"] as? String ?? "en"
		locale = name == "en" ? nil : name
		return name
	}

	/// The locales eBiblia has book names for, English first.
	public static var locales: [EbLocale] {
		((try? EbCall.object { eb_locales($0) }) as? [[String: Any]] ?? []).compactMap { item in
			(item["name"] as? String).map { EbLocale(name: $0, description: item["description"] as? String ?? $0) }
		}
	}

	/// The versification systems ("KJV", "NRSV", ...).
	public static var systems: [String] {
		(try? EbCall.object { eb_versification_systems($0) }) as? [String] ?? []
	}

	/// The books of a system in canonical order, named in `locale`; an unknown system gives KJV's.
	public static func books(_ system: String) -> [EbVersificationBook] {
		let locale = locale
		let key = system + "\u{0}" + (locale ?? "")
		state.lock()
		if let books = booksBySystem[key] { state.unlock(); return books }
		state.unlock()
		let found = (try? EbCall.object { eb_versification_books(system, locale, $0) }) as? [String: Any]
		let books = (found?["books"] as? [[String: Any]] ?? []).compactMap { book -> EbVersificationBook? in
			guard let osis = book["osis"] as? String, let name = book["name"] as? String else { return nil }
			return EbVersificationBook(name: name, osis: osis, versesPerChapter: book["versesPerChapter"] as? [Int] ?? [],
			                           newTestament: book["newTestament"] as? Bool ?? false,
			                           abbreviation: book["abbreviation"] as? String ?? osis,
			                           englishName: book["englishName"] as? String ?? name)
		}
		if !books.isEmpty {
			state.lock()
			booksBySystem[key] = books
			state.unlock()
		}
		return books
	}

	/// The books' names by OSIS id.
	static func bookNames(_ system: String) -> [String: String] {
		Dictionary(books(system).map { ($0.osis, $0.name) }, uniquingKeysWith: { first, _ in first })
	}

	/// The verses a reference names ("Jn 3:16", "1 Cor 13", "Rom 5, 8:1-4", "Gen.1.1"), read in a system (nil: KJV) with the
	/// book names of `locale` and English ones; numbers before a book name nothing. `EbLibrary.passage` gives a work's verses,
	/// with their words.
	public static func verses(inReference reference: String, versification: String? = nil) -> [EbVerse] {
		(try? EbCall.decode([EbVerse].self) { eb_verses(reference, versification, locale, $0) }) ?? []
	}

	/// What a reference names, its book written out in full ("3 John 1:2", "John 3:16-18", "Jude"): in `locale`, in English or
	/// another of SWORD's languages, or as its OSIS id. Nil when there is no such book, or what follows it is not a chapter and
	/// verses. `verses(inReference:versification:)` reads what a reader types.
	public static func reference(_ text: String) -> EbReference? {
		(try? EbCall.decode(EbReference?.self) { eb_reference(text, locale, $0) }) ?? nil
	}

	/// A reference as a tab's title shows it: the book cut to three letters (as a reader sees letters: one with its marks is one),
	/// keeping a number before it ("1 Corinthians 3:16" is "1 Cor 3:16", "1. Mose 3:1" is "1. Mos 3:1"); a book of three letters
	/// or fewer whole; text with no space (the app's name) as it is.
	public static func titleReference(_ text: String) -> String {
		(try? EbCall.decode(String.self) { eb_reference_title(text, $0) }) ?? text
	}

	/// The line put above copied verses: "John 3:16 KJV", "John 3:16–18 KJV" (an en dash), or the reference alone with no
	/// module. `chapter` is the chapter's reference as shown ("3 John 1").
	public static func copyReferenceLine(chapter: String, firstVerse: Int, lastVerse: Int, module: String?) -> String {
		let line = try? EbCall.decode(String.self) {
			eb_reference_copy_line(chapter, Int32(clamping: firstVerse), Int32(clamping: lastVerse), module, $0)
		}
		return line ?? "\(chapter):\(firstVerse)"
	}
}
