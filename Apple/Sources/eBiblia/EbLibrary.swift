// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The apps' API over eBiblia's C interface: the installed modules and Bibles, reading, looking up and searching them. The
// API and how it behaves: docs/API.md.

import Foundation

/// A module's facts, as the lists, the readers and the About page need them.
public struct EbModuleInfo: Equatable, Decodable {
	public var name: String
	/// The description, or the name when it has none: the text a row shows.
	public var title: String
	public var description: String
	/// SWORD's type string ("Biblical Texts", "Commentaries", "Lexicons / Dictionaries", "Generic Books").
	public var type: String
	/// The list the apps show it in; nil for one shown in none (a glossary, an essay, a general book).
	public var kind: EbModuleKind?
	/// The conf's Category ("Daily Devotional", "Glossaries", ...), nil when it has none.
	public var category: String?
	/// As `EbLanguage.code` writes it ("de"); "en" when the conf names none.
	public var language: String
	public var version: String?
	public var sourceType: String?
	/// "KJV" when the conf names none.
	public var versification: String
	public var rightToLeft: Bool
	public var unicode: Bool
	public var osisQToTick: Bool
	/// A Bible or commentary: its entries are keyed by verse.
	public var verseKeyed: Bool
	/// Enciphered (its conf has a CipherKey entry).
	public var encrypted: Bool
	/// Enciphered and no key entered: it cannot be read until one is.
	public var locked: Bool
	public var declaresGreekAccents: Bool
	public var declaresHebrewPoints: Bool
	public var declaresCantillation: Bool
	/// A devotional whose days are chapters to read (`readingChapters(forPlan:key:bible:)`).
	public var readingPlan: Bool
	/// What it takes installed, in bytes, as its conf says.
	public var installSize: Int64?
	/// A module the apps do not list (a utility one).
	public var utility: Bool
	/// Why eBiblia does not read it, or nil.
	public var refused: String?
}

/// The kinds of module the reader's lists show.
public enum EbModuleKind: String, Decodable {
	case bible, commentary, dictionary, devotional

	/// SWORD's type string for the kind (a devotional is a dictionary with a Category of its own).
	public var type: String {
		switch self {
		case .bible: return "Biblical Texts"
		case .commentary: return "Commentaries"
		case .dictionary, .devotional: return "Lexicons / Dictionaries"
		}
	}
}

/// One entry of a chapter: verse 0 is the chapter's introduction.
public struct EbRawEntry: Equatable {
	public var verse: Int
	public var text: String
	/// The entry shares the one before's text (a note on several verses); `text` is that text.
	public var linked: Bool

	public init(verse: Int, text: String, linked: Bool = false) {
		self.verse = verse
		self.text = text
		self.linked = linked
	}
}

public struct EbRawChapter: Equatable {
	/// The OSIS id ("Ps").
	public var book: String
	public var chapter: Int
	public var entries: [EbRawEntry]
}

/// A verse of a passage, with its words (`EbLibrary.passage(forModule:reference:from:limit:)`).
public struct EbPassageVerse: Equatable, Decodable {
	/// Where it is; a bridge is at its first verse, and named whole ("John 3:16-17").
	public var verse: EbVerse
	/// The last verse of a bridge, or nil.
	public var lastVerse: Int?
	/// The words alone (no headings, notes or markers).
	public var text: String
}

/// An entry of a dictionary-like module: a key and its text.
public struct EbEntry: Equatable {
	public var key: String
	public var raw: String
}

/// A verse of a chapter as plain text, the words alone (no headings, notes or markers), as the search reads it.
public struct EbVerseText: Equatable {
	/// For a title, the verse it stands before (0 when none follows).
	public var verse: Int
	/// The last verse of a bridge, or nil.
	public var lastVerse: Int?
	/// A psalm's canonical title.
	public var title: Bool
	public var text: String
}

/// A field of a module's About page, as the library works it out.
public struct EbAboutField: Equatable {
	public enum Kind: String {
		/// `text` as it is.
		case plain
		/// `text` was RTF in the conf, made plain text.
		case rtf
		/// `text` is a language code, for the app to name.
		case language
		/// `features` are the module's features, localisation keys.
		case features
	}

	/// A localisation key ("AboutModuleName").
	public var title: String
	public var kind: Kind
	public var text: String
	public var features: [String]
	/// The text starts a line of its own.
	public var block: Bool
}

/// A USFM Bible as its repository's catalogue describes it.
public struct EbUsfmRecord: Codable, Equatable, Identifiable {
	/// The repository's id for it, which names its download and its folder ("eng-kjv2006").
	public var id: String
	/// As the repository writes it ("deu"); `EbLanguage` names it.
	public var languageCode: String
	/// The language in itself ("Deutsch"), and in English ("German, Standard"), as the repository says.
	public var languageName: String
	public var languageNameInEnglish: String
	public var title: String
	public var shortTitle: String
	public var description: String
	public var copyright: String
	/// Its licence allows passing it on.
	public var redistributable: Bool
	/// "2026-12-02".
	public var updateDate: String
	public var oldTestamentBooks: Int
	public var newTestamentBooks: Int
	public var deuterocanonBooks: Int
	public var rightToLeft: Bool
	/// A versification chosen for it (one of `EbVersification.systems`), or nil: the nearest to its books.
	public var chosenVersification: String?
	/// The repository it came from; nil for a Bible installed before this was recorded (eBible.org's).
	public var repositoryID: String?
}

/// An installed USFM Bible.
public struct EbUsfmBible: Equatable, Decodable {
	/// Its folder's name: the name it is read, searched and removed by.
	public var name: String
	public var title: String
	public var shortName: String
	public var folder: String
	/// Its catalogue's record of it.
	public var record: EbUsfmRecord
}

/// What a work is, by name (`EbLibrary.work(named:)`): a SWORD module or a USFM Bible, as a reader's module button and the lists
/// name it.
public struct EbWork: Equatable, Decodable {
	public var name: String
	/// A USFM Bible (eBible.org's, or one uploaded), not a SWORD module.
	public var isUsfm: Bool
	/// A SWORD module's description (or its name); a USFM Bible's title.
	public var title: String
	/// The name on a module button: a SWORD module's name; a USFM Bible's short name ("KJV2006" for "eng-kjv2006").
	public var shortName: String

	enum CodingKeys: String, CodingKey {
		case name, isUsfm = "usfm", title, shortName
	}
}

/// Where a Strong's number or a morphology code is explained (`EbLibrary.lexicon(for:preferring:)`).
public struct EbLexiconEntry: Equatable, Decodable {
	/// The number or code as it is shown: "H7225", "N-NSF". Bare digits are a Greek number.
	public var title: String
	/// The feature of the modules that explain it: "GreekDef", "HebrewDef", "GreekParse" or "HebrewParse"; nil when no module
	/// explains its kind (Strong's tense numbers).
	public var feature: String?
	/// The installed lexicons looked in: none when none of the kind is installed.
	public var modules: [String]
	/// The first that has it, and its key there; nil when none has.
	public var module: String?
	public var key: String?
}

/// The installed SWORD modules and USFM Bibles, read through eBiblia. One shared library serves the app. Its calls may be
/// made from any thread at once; long ones (installing, building an index) are to be made off the main thread, and do not
/// hold reading up. It sees modules installed or removed by anyone: it reads its folders again by itself when a conf has
/// changed.
public final class EbLibrary {

	/// Posted when modules were installed or removed by anyone: a library that observes changes reads its folders again.
	public static let modulesChangedNotification = Notification.Name("NotificationModulesChanged")

	/// The folder of SWORD modules (mods.d and modules).
	public let path: String
	/// Where USFM Bibles are kept, or nil for none.
	public let usfmFolder: String?
	/// Where the search indexes are kept, or nil for each beside its module or Bible (`ebiblia-index` in its folder).
	public let indexFolder: String?

	let handle: OpaquePointer
	private var observer: NSObjectProtocol?

	/// Opens the library in `path`. `usfmFolder` holds the USFM Bibles (made when first written to); the search indexes are
	/// kept beside each module or Bible, or in `indexFolder` when one is given. Nil when the folder cannot be read.
	public init?(path: String = NSSearchPathForDirectoriesInDomains(.documentDirectory, .userDomainMask, true)[0],
	             usfmFolder: String? = nil, indexFolder: String? = nil, observesChanges: Bool = true) {
		var opened: OpaquePointer?
		guard (try? EbCall.json({ eb_library_open(path, usfmFolder, indexFolder, &opened, $0) })) != nil, let opened else { return nil }
		handle = opened
		self.path = path
		self.usfmFolder = usfmFolder
		self.indexFolder = indexFolder
		if observesChanges {
			observer = NotificationCenter.default.addObserver(forName: Self.modulesChangedNotification, object: nil, queue: nil) { [weak self] _ in
				self?.reload()
			}
		}
	}

	deinit {
		if let observer { NotificationCenter.default.removeObserver(observer) }
		eb_library_close(handle)
	}

	/// Reads the folders again: modules were installed or removed.
	public func reload() {
		_ = try? EbCall.json { eb_library_reload(handle, $0) }
	}

	// MARK: The modules

	/// The listed modules' facts, by name (utility modules left out).
	public var modules: [EbModuleInfo] {
		(try? EbCall.decode([EbModuleInfo].self) { eb_library_modules(handle, $0) }) ?? []
	}

	public var moduleNames: [String] { modules.map(\.name) }

	/// A module's facts, listed or not; nil when there is none of that name.
	public func info(forModule name: String) -> EbModuleInfo? {
		try? EbCall.decode(EbModuleInfo.self) { eb_library_module(handle, name, $0) }
	}

	/// Whether the module declares a feature ("GreekDef", "HebrewDef", "GreekParse", "StrongsNumbers", ...).
	public func hasFeature(_ feature: String, module name: String) -> Bool {
		(try? EbCall.object { eb_library_has_feature(handle, name, feature, $0) }) as? Bool ?? false
	}

	/// A value from the module's conf (`DistributionLicense`, `About`, `InstallSize`, ...), nil when the conf has none.
	public func configEntry(_ key: String, module name: String) -> String? {
		(try? EbCall.object { eb_library_config_entry(handle, name, key, $0) }) as? String
	}

	/// The modules of a kind, by name: the apps' lists (a dictionary here is one with no category of its own).
	public func modules(of kind: EbModuleKind) -> [EbModuleInfo] { modules.filter { $0.kind == kind } }

	/// The modules that declare a feature ("GreekDef", "HebrewDef", "GreekParse"), by name.
	public func modules(withFeature feature: String) -> [EbModuleInfo] {
		modules.filter { hasFeature(feature, module: $0.name) }
	}

	/// The installed USFM Bibles, by title.
	public var usfmBibles: [EbUsfmBible] {
		(try? EbCall.decode([EbUsfmBible].self) { eb_library_usfm_bibles(handle, $0) }) ?? []
	}

	/// What the work of that name is: a SWORD module first, as everywhere a work is found by name, else a USFM Bible. Nil when
	/// neither is installed.
	public func work(named name: String) -> EbWork? {
		(try? EbCall.decode(EbWork?.self) { eb_library_work(handle, name, $0) }) ?? nil
	}

	// MARK: Installing and removing

	/// Installs the modules in an unpacked folder of modules (mods.d and modules), each replacing an installed one of its
	/// name. The names installed; one eBiblia does not read is refused, and not named.
	@discardableResult
	public func installFromFolder(_ folder: String) -> [String] {
		installed { eb_library_install_folder(handle, folder, $0) }
	}

	/// Installs the modules of a zip laid out as a library, as `installFromFolder`.
	@discardableResult
	public func installFromZip(_ zip: String) -> [String] {
		installed { eb_library_install_zip(handle, zip, $0) }
	}

	private func installed(_ body: (UnsafeMutablePointer<eb_buffer>) -> Int32) -> [String] {
		let results = (try? EbCall.object(body)) as? [[String: Any]] ?? []
		return results.filter { $0["installed"] as? Bool == true }.compactMap { $0["name"] as? String }
	}

	/// Removes a module (or, with no SWORD module of that name, the USFM Bible) and its search index.
	@discardableResult
	public func remove(module name: String) -> Bool {
		(try? EbCall.json { eb_library_remove(handle, name, $0) }) != nil
	}

	// MARK: Locked modules

	/// Keeps the key the reader entered in the module's conf; a nil key takes it out, leaving the module
	/// locked. False for a module that is not enciphered, or a key a conf cannot hold.
	@discardableResult
	public func setCipherKey(_ key: String?, module name: String) -> Bool {
		(try? EbCall.json { eb_library_set_cipher_key(handle, name, key, $0) }) != nil
	}

	/// Gives the keys an app kept itself (in its preferences) to the modules still locked, so they are kept in
	/// their confs from now on. The names given a key.
	@discardableResult
	public func adoptCipherKeys(_ keys: [String: String]) -> [String] {
		keys.sorted { $0.key < $1.key }.compactMap { name, key in
			guard info(forModule: name)?.locked == true, setCipherKey(key, module: name) else { return nil }
			return name
		}
	}

	// MARK: Reading

	/// A whole chapter in the module's own markup: `reference` ("Genesis 1", "1. Mose 1") is read in the module's
	/// versification with the book names of `EbVersification.locale` and English ones. Nil when the module is not there or not
	/// verse-keyed, is locked, or has no such chapter.
	public func rawChapter(forModule name: String, reference: String) -> EbRawChapter? {
		guard let place = verse(of: reference, module: name) else { return nil }
		return rawChapter(forModule: name, book: place.book, chapter: place.chapter)
	}

	/// A whole chapter in the module's own markup, by its book's OSIS id ("Ps") and number.
	public func rawChapter(forModule name: String, book: String, chapter: Int) -> EbRawChapter? {
		guard let table = try? EbCall.table({ eb_library_chapter(handle, name, book, Int32(chapter), $0) }) else { return nil }
		let entries = (0..<table.rows).map {
			EbRawEntry(verse: table.cell($0, EB_CHAPTER_VERSE), text: table.string($0, EB_CHAPTER_TEXT),
			           linked: table.cell($0, EB_CHAPTER_LINKED) != 0)
		}
		return EbRawChapter(book: book, chapter: chapter, entries: entries)
	}

	/// A whole chapter as plain text (eBiblia's own: the words alone, as the search and its result rows read them), for the
	/// source types ScriptureViewer has no parser for. A psalm's title starts the verse it stands before; a bridge is given at
	/// its first verse.
	public func plainChapter(forModule name: String, reference: String) -> EbRawChapter? {
		guard let place = verse(of: reference, module: name),
		      let verses = verseTexts(forModule: name, book: place.book, chapter: place.chapter) else { return nil }
		var entries: [EbRawEntry] = []
		var title: String?
		for verse in verses {
			if verse.title {
				title = verse.text
				continue
			}
			entries.append(EbRawEntry(verse: verse.verse, text: title.map { $0 + "\n" + verse.text } ?? verse.text))
			title = nil
		}
		return EbRawChapter(book: place.book, chapter: place.chapter, entries: entries)
	}

	/// A chapter's verses as plain text, the words alone (a psalm's canonical title its own row), from a Bible or
	/// commentary, SWORD's or USFM.
	public func verseTexts(forModule name: String, book: String, chapter: Int) -> [EbVerseText]? {
		guard let table = try? EbCall.table({ eb_library_verse_texts(handle, name, book, Int32(chapter), $0) }) else { return nil }
		return (0..<table.rows).map {
			let last = table.cell($0, EB_VERSE_LAST_VERSE)
			return EbVerseText(verse: table.cell($0, EB_VERSE_VERSE), lastVerse: last == 0 ? nil : last,
			                   title: table.cell($0, EB_VERSE_TITLE) != 0, text: table.string($0, EB_VERSE_TEXT))
		}
	}

	/// The verses a reference names in a Bible or commentary (SWORD's or USFM), each with its words alone, in the reference's
	/// order: one verse, or a whole list ("Ps 2:1; 3:4-6, 8; Mt 5:3", "Gen.1.1 Gen.1.2"). It is read in the work's own books, named
	/// in `EbVersification.locale` or in English, and in a USFM Bible also as that Bible names them. `place` is where the reference
	/// is written ("Judges 6:17"), for one that begins with no book ("8:2; 1Sa 14:9"). A verse the work has no words for is left
	/// out; at most `limit` are given. Nil when there is no such Bible or commentary, or it cannot be read.
	public func passage(forModule name: String, reference: String, from place: String? = nil, limit: Int? = nil) -> [EbPassageVerse]? {
		let most = limit.map { UInt32(clamping: max($0, 1)) } ?? 0
		return try? EbCall.decode([EbPassageVerse].self) {
			eb_library_passage(handle, name, reference, place, most, EbVersification.locale, $0)
		}
	}

	/// An entry of a dictionary-like module, found as SWORD finds it (case aside; Strong's numbers with or without their
	/// zeros); nil for a Bible or commentary, or a key it does not have.
	public func entry(forModule name: String, key: String) -> EbEntry? {
		guard let entry = (try? EbCall.object({ eb_library_entry(handle, name, key, $0) })) as? [String: Any],
		      let found = entry["key"] as? String, let text = entry["text"] as? String else { return nil }
		return EbEntry(key: found, raw: text)
	}

	/// The chapter `count` chapters on from a reference's ("John 3"; -1 the one before, 0 the chapter itself) in a Bible's or
	/// commentary's books, across their boundaries and over the chapters a USFM Bible lacks. The reference may name its book in
	/// `EbVersification.locale`, in English or by its OSIS id. Nil past either end, and when the work has no such book.
	public func step(inModule name: String, from reference: String, by count: Int) -> EbWorkChapter? {
		guard let count = Int32(exactly: count) else { return nil }
		return (try? EbCall.decode(EbWorkChapter?.self) {
			eb_library_step(handle, name, reference, count, EbVersification.locale, $0)
		}) ?? nil
	}

	/// The chapters of a Bible or commentary a reference names ("Genesis 4-7", "Ps 1; 3:2"), each once, in the order it names them;
	/// read as `passage` reads it.
	public func chapters(inModule name: String, reference: String) -> [EbWorkChapter] {
		(try? EbCall.decode([EbWorkChapter].self) { eb_library_chapters(handle, name, reference, EbVersification.locale, $0) }) ?? []
	}

	/// The chapters of `bible` a reading plan's day (`key`, "11.10") sends the reader to, each once, in order; empty when its entry
	/// names none. Nil when there is no such plan, day or Bible.
	public func readingChapters(forPlan name: String, key: String, bible: String) -> [EbWorkChapter]? {
		try? EbCall.decode([EbWorkChapter].self) { eb_library_reading(handle, name, key, bible, EbVersification.locale, $0) }
	}

	/// Where a reference points in the module's versification: its first verse.
	func verse(of reference: String, module name: String) -> EbVerse? {
		EbVersification.verses(inReference: reference, versification: info(forModule: name)?.versification).first
	}

	// MARK: Dictionaries

	/// The keys of a dictionary, in the module's order, as they are shown ("Aaron", "03588", "N-NSF"): with `matching`, those that
	/// hold it, case and accents aside. Every call that takes a key takes one of these.
	public func dictionaryKeys(_ name: String, matching text: String? = nil) -> [String] {
		guard let table = try? EbCall.table({ eb_library_keys(handle, name, text, $0) }) else { return [] }
		return (0..<table.rows).map { table.string($0, EB_KEY_TEXT) }
	}

	/// What a dictionary's key stands for, to show beside it in a list: the word a Strong's number ("03588") numbers, or the first
	/// line of what a module of morphology codes says of a code, whole. Nil for any other key. It reads the entry, so ask only for
	/// the keys on screen.
	public func keyMeaning(_ key: String, module name: String) -> String? {
		(try? EbCall.object { eb_library_key_meaning(handle, name, key, $0) }) as? String
	}

	/// The installed lexicon that explains a Strong's number or a morphology code, given as a text's word carries it
	/// ("strong:H7225", "G3056", "robinson:N-NSF"): its entry is `entryText(forModule:key:)`'s, of the module and key found.
	/// `preferred` are looked in first (the reader's choice, the app's own), then every other lexicon of the kind. Nil for a token
	/// that is neither.
	public func lexicon(for token: String, preferring preferred: [String] = []) -> EbLexiconEntry? {
		let names = (try? JSONEncoder().encode(preferred)).map { String(decoding: $0, as: UTF8.self) }
		return (try? EbCall.decode(EbLexiconEntry?.self) { eb_library_lexicon(handle, token, names, $0) }) ?? nil
	}

	// MARK: About

	/// The module's About page: its fields as the library works them out.
	public func about(forModule name: String, currentVersion: String? = nil) -> [EbAboutField] {
		Self.aboutFields(from: try? EbCall.object { eb_library_about(handle, name, currentVersion, $0) })
	}

	static func aboutFields(from json: Any?) -> [EbAboutField] {
		(json as? [[String: Any]] ?? []).compactMap { field in
			guard let title = field["title"] as? String, let kind = (field["kind"] as? String).flatMap(EbAboutField.Kind.init) else { return nil }
			return EbAboutField(title: title, kind: kind, text: field["text"] as? String ?? "", features: field["features"] as? [String] ?? [],
			                    block: field["block"] as? Bool ?? false)
		}
	}

	// MARK: Searching

	/// Whether a Bible or commentary (SWORD's or a USFM Bible) has a current search index.
	public func hasSearchIndex(_ name: String) -> Bool {
		(try? EbCall.object { eb_library_has_index(handle, name, $0) }) as? Bool ?? false
	}

	/// The bytes its current search index takes, or nil when it has none.
	public func searchIndexSize(_ name: String) -> Int64? {
		((try? EbCall.object { eb_library_index_size(handle, name, $0) }) as? NSNumber)?.int64Value
	}

	/// Searches a Bible or commentary: the verses found, in the work's order; a psalm's title only when its verse is not found
	/// too. Nil when it fails: no such module, not searchable, no index (build it first), or a range's book it does not have.
	public func search(module name: String, for search: EbSearch, in range: EbSearchRange = .all) -> [EbSearchHit]? {
		let (kind, book): (Int32, String?)
		switch range {
		case .all: (kind, book) = (EB_RANGE_ALL, nil)
		case .oldTestament: (kind, book) = (EB_RANGE_OLD_TESTAMENT, nil)
		case .newTestament: (kind, book) = (EB_RANGE_NEW_TESTAMENT, nil)
		case .book(let reference): (kind, book) = (EB_RANGE_BOOK, reference)
		}
		guard let table = try? EbCall.table({
			eb_library_search(handle, name, search.text, search.how, kind, book, EbVersification.locale, $0)
		}) else { return nil }
		return (0..<table.rows).map { row in
			let last = table.cell(row, EB_HIT_LAST_VERSE)
			return EbSearchHit(book: table.string(row, EB_HIT_BOOK), chapter: table.cell(row, EB_HIT_CHAPTER),
			                   verse: table.cell(row, EB_HIT_VERSE), lastVerse: last == 0 ? nil : last,
			                   title: table.cell(row, EB_HIT_TITLE) != 0, text: table.string(row, EB_HIT_TEXT),
			                   englishText: table.string(row, EB_HIT_ENGLISH_TEXT))
		}
	}

	/// Where the words a search finds are in a chapter's text, as `text(forModule:book:chapter:options:)` gives it for the same
	/// `options`: to mark them when a result is opened. A word or its possessive, not a longer word; the whole of a word whose
	/// beginning was typed; a phrase where its words follow one another; the words that carry a Strong's number. Nothing in
	/// headings and notes, which are not searched. Empty when there is nothing to mark, or no such chapter. No index is needed.
	public func searchMarks(forModule name: String, book: String, chapter: Int, options: EbTextOptions, search: EbSearch) -> [EbTextRange] {
		guard let table = try? EbCall.table({
			eb_library_search_marks(handle, name, book, Int32(clamping: chapter), options.rawValue, search.text, search.how, $0)
		}) else { return [] }
		return (0..<table.rows).map { EbTextRange(start: table.cell($0, EB_MARK_START), length: table.cell($0, EB_MARK_LENGTH)) }
	}

	/// The marks in a chapter named by a reference ("John 3"), read as `text(forModule:reference:options:)` reads it.
	public func searchMarks(forModule name: String, reference: String, options: EbTextOptions, search: EbSearch) -> [EbTextRange] {
		guard let place = verse(of: reference, module: name) else { return [] }
		return searchMarks(forModule: name, book: place.book, chapter: place.chapter, options: options, search: search)
	}

	/// Builds the module's search index in place of any it had (seconds: call it off the main thread); `progress` is told
	/// the percentage done, and `cancelled` asked whether to stop (cancelled, nothing is kept). `EB_OK`, else the failure's
	/// status (`EB_ERR_CANCELLED` and the others).
	@discardableResult
	public func createSearchIndex(_ name: String, progress: ((Int) -> Void)? = nil, cancelled: (() -> Bool)? = nil) -> Int32 {
		var last = -1
		let handler = EbProgressHandler(report: { done, total in
			guard total > 0 else { return }
			let percent = Int(min(done, total) * 100 / total)
			if percent != last {
				last = percent
				progress?(percent)
			}
		}, cancelled: cancelled)
		return EbCall.status { out in handler.with { eb_library_build_index(handle, name, $0, out) } }
	}

	public func deleteSearchIndex(_ name: String) {
		_ = try? EbCall.json { eb_library_delete_index(handle, name, $0) }
	}

	/// "Did you mean …?": for each whole word of a search the index lacks, its closest words (at most `limit`).
	public func suggestions(module name: String, for search: EbSearch, limit: Int = 5) -> [EbSuggestion] {
		(try? EbCall.decode([EbSuggestion].self) {
			eb_library_suggestions(handle, name, search.text, search.how, UInt32(clamping: limit), $0)
		}) ?? []
	}

	/// What was typed with the closest words put in for those the index lacks, the rest as it was, to search the same way; nil
	/// when nothing is to change.
	public func didYouMean(module name: String, for search: EbSearch) -> String? {
		(try? EbCall.object { eb_library_did_you_mean(handle, name, search.text, search.how, $0) }) as? String
	}
}
