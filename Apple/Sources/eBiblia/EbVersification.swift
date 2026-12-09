// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// Versifications, book names and references, and the interface language they are written in, chosen once for the app.
// Not tied to a library; the same calls as Kotlin's EbVersification.

import Foundation

/// One book of a versification system.
public struct EbVersificationBook: Equatable {
	/// As the locale names it ("III John", "Genèse").
	public var name: String
	/// "Gen".
	public var osis: String
	/// The verses in each chapter, first chapter first.
	public var versesPerChapter: [Int]
	public var newTestament: Bool
	/// The name as the app shows it: Roman numerals as digits, and no "of John" ("III John" is "3 John").
	public var displayName: String
	public var abbreviation: String
	/// SWORD's English name ("Genesis").
	public var englishName: String

	public var chapters: Int { versesPerChapter.count }
}

/// A verse a reference names.
public struct EbVerse: Equatable {
	/// The OSIS id ("John").
	public var book: String
	public var chapter: Int
	public var verse: Int
	/// "John.3.16".
	public var osis: String
	/// In the locale, as SWORD writes it ("III John 1:2").
	public var text: String
	/// As the apps show it ("3 John 1:2").
	public var displayText: String
}

/// A locale eBiblia has book names for.
public struct EbLocale: Equatable {
	/// "de", "pt_BR".
	public var name: String
	public var description: String
}

/// Versification systems, book names and references, in the interface language chosen once with `chooseLocale`. Not tied to a
/// library.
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
			                           displayName: book["displayName"] as? String ?? name,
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

	/// The books' names as the apps show them, by OSIS id.
	static func bookNames(_ system: String) -> [String: String] {
		Dictionary(books(system).map { ($0.osis, $0.displayName) }, uniquingKeysWith: { first, _ in first })
	}

	/// SWORD's English name for a book named in `locale` ("1. Mose" is "Genesis"); the name itself when it is not known.
	public static func englishBookName(_ name: String) -> String {
		(try? EbCall.object { eb_english_book_name(name, locale, $0) }) as? String ?? name
	}

	/// The verses a reference names ("Jn 3:16", "1 Cor 13", "Rom 5, 8:1-4", "Gen.1.1"), read in a system (nil: KJV) with the
	/// book names of `locale` and English ones.
	public static func verses(inReference reference: String, versification: String? = nil) -> [EbVerse] {
		((try? EbCall.object { eb_verses(reference, versification, locale, $0) }) as? [[String: Any]] ?? []).compactMap { verse in
			guard let book = verse["book"] as? String, let chapter = verse["chapter"] as? Int, let number = verse["verse"] as? Int
			else { return nil }
			let text = verse["text"] as? String ?? ""
			return EbVerse(book: book, chapter: chapter, verse: number, osis: verse["osis"] as? String ?? "", text: text,
			               displayText: verse["displayText"] as? String ?? text)
		}
	}

	/// The verses a passage names, one reference each as the apps write them ("Genesis 4:25", "Genesis 4:26").
	public static func verseReferences(forPassage reference: String, versification: String) -> [String] {
		verses(inReference: reference, versification: versification).map(\.displayText)
	}

	/// A reference with SWORD's Roman numerals as digits ("III John 1:1" is "3 John 1:1").
	public static func referenceString(_ reference: String) -> String {
		reference.replacingOccurrences(of: "III ", with: "3 ").replacingOccurrences(of: "II ", with: "2 ")
			.replacingOccurrences(of: "I ", with: "1 ").replacingOccurrences(of: " of John ", with: " ")
	}

	// MARK: Paratext's versifications

	/// One of Paratext's six versifications (for USFM Bibles), by its code ("eng") or name ("English"), in any case; nil for any
	/// other name.
	public static func paratextSystem(_ name: String) -> EbParatextVersification? {
		try? EbCall.decode(EbParatextVersification.self) { eb_versification_paratext(name, $0) }
	}

	/// Paratext's six versifications, in Paratext's numbering (Original, Septuagint, Vulgate, English, Russian Protestant, Russian
	/// Orthodox).
	public static var paratextSystems: [EbParatextVersification] {
		(try? EbCall.decode([EbParatextVersification].self) { eb_versification_paratext(nil, $0) }) ?? []
	}
}
