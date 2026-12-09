// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd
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
	public var language: String?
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

/// A module as a list shows it.
public struct EbModuleSummary: Equatable {
	public var name: String
	/// The module's description, or its name when it has none.
	public var title: String
	public var type: String
	public var kind: EbModuleKind?
	public var category: String?
	public var language: String?
	public var version: String?
	/// Enciphered and not yet unlocked.
	public var locked: Bool

	init(_ info: EbModuleInfo) {
		name = info.name
		title = info.title
		type = info.type
		kind = info.kind
		category = info.category
		language = info.language
		version = info.version
		locked = info.locked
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

/// An entry of a dictionary-like module, or a passage's verse: a key and its text.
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

/// An installed USFM Bible.
public struct EbUsfmBible: Equatable {
	/// Its folder's name: the name it is read, searched and removed by.
	public var name: String
	public var title: String
	public var shortName: String?
	public var folder: String
	/// Its catalogue record (JSON, the apps' EBUSFMTranslation keys).
	public var record: Data

	init?(json: Any) {
		guard let object = json as? [String: Any], let name = object["name"] as? String else { return nil }
		self.name = name
		title = object["title"] as? String ?? name
		shortName = object["shortName"] as? String
		folder = object["folder"] as? String ?? ""
		record = object["record"].flatMap { try? JSONSerialization.data(withJSONObject: $0, options: [.sortedKeys]) } ?? Data("null".utf8)
	}
}

/// The installed SWORD modules and USFM Bibles, read through eBiblia. One shared library serves the app. Its calls may be
/// made from any thread at once; long ones (installing, building an index) are to be made off the main thread, and do not
/// hold reading up. It sees modules installed or removed by anyone: it reads its folders again by itself when a conf has
/// changed.
public final class EbLibrary {

	/// Posted when modules were installed or removed by anyone: a library that observes changes reads its folders again.
	public static let modulesChangedNotification = Notification.Name("NotificationModulesChanged")

	/// The words of a module's About page (its titles and feature names, localisation keys) in the reader's language.
	nonisolated(unsafe) public static var localise: (String) -> String = { $0 }

	/// The name of a language from its code, in the reader's language.
	nonisolated(unsafe) public static var languageName: (String) -> String = { $0 }

	/// The folder of SWORD modules (mods.d and modules).
	public let path: String
	/// Where USFM Bibles are kept, or nil for none.
	public let usfmFolder: String?
	/// Where the search indexes are kept, or nil for each beside its module or Bible (`ebiblia-index` in its folder).
	public let indexFolder: String?

	let handle: OpaquePointer
	private var observer: NSObjectProtocol?
	private let lock = NSLock()
	/// The keys of the dictionaries read this run, by module name; guarded by `lock`.
	private var dictionaryKeysInMemory: [String: [String]] = [:]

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
	public var moduleInfos: [EbModuleInfo] {
		(try? EbCall.decode([EbModuleInfo].self) { eb_library_modules(handle, $0) }) ?? []
	}

	public var moduleNames: [String] { moduleInfos.map(\.name) }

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
	public func modules(of kind: EbModuleKind) -> [EbModuleSummary] {
		moduleInfos.filter { $0.kind == kind }.map(EbModuleSummary.init).sorted { $0.name < $1.name }
	}

	/// Every listed module, by name.
	public var allModules: [EbModuleSummary] {
		moduleInfos.map(EbModuleSummary.init).sorted { $0.name < $1.name }
	}

	/// The installed modules that declare a feature ("GreekDef", "HebrewDef", "GreekParse"), by name.
	public func modules(withFeature feature: String) -> [EbModuleSummary] {
		allModules.filter { hasFeature(feature, module: $0.name) }
	}

	/// The installed USFM Bibles, by title.
	public var usfmBibles: [EbUsfmBible] {
		((try? EbCall.object { eb_library_usfm_bibles(handle, $0) }) as? [Any] ?? []).compactMap(EbUsfmBible.init(json:))
	}

	// MARK: Installing and removing

	/// Installs the modules in an unpacked folder of modules (mods.d and modules), each replacing an installed one of its
	/// name. The names installed; one eBiblia does not read is refused, and not named.
	@discardableResult
	public func installModules(fromFolder folder: String) -> [String] {
		installed { eb_library_install_folder(handle, folder, $0) }
	}

	/// Installs the modules of a zip laid out as a library, as `installModules(fromFolder:)`.
	@discardableResult
	public func installModules(fromZip zip: String) -> [String] {
		installed { eb_library_install_zip(handle, zip, $0) }
	}

	private func installed(_ body: (UnsafeMutablePointer<eb_buffer>) -> Int32) -> [String] {
		let results = (try? EbCall.object(body)) as? [[String: Any]] ?? []
		return results.filter { $0["installed"] as? Bool == true }.compactMap { $0["name"] as? String }
	}

	/// Removes a module (or, with no SWORD module of that name, the USFM Bible), its search index and its dictionary keys.
	@discardableResult
	public func remove(module name: String) -> Bool {
		releaseDictionaryKeys(name)
		return (try? EbCall.json { eb_library_remove(handle, name, $0) }) != nil
	}

	// MARK: Locked modules

	/// Enciphered, with no key entered.
	public func isLocked(_ info: EbModuleInfo) -> Bool { info.locked }

	/// Whether the module is enciphered and not yet unlocked.
	public func isLocked(module name: String) -> Bool { info(forModule: name)?.locked ?? false }

	/// Whether the module is enciphered (its conf has a CipherKey entry).
	public func isEncrypted(_ name: String) -> Bool { info(forModule: name)?.encrypted ?? false }

	/// Keeps the key the reader entered in the module's conf; a nil key takes it out, leaving the module
	/// locked. False for a module that is not enciphered, or a key a conf cannot hold.
	@discardableResult
	public func unlock(moduleNamed name: String, key: String?) -> Bool {
		(try? EbCall.json { eb_library_set_cipher_key(handle, name, key, $0) }) != nil
	}

	/// Gives the keys an app kept itself (in its preferences) to the modules still locked, so they are kept in
	/// their confs from now on. The names given a key.
	@discardableResult
	public func adoptCipherKeys(_ keys: [String: String]) -> [String] {
		keys.sorted { $0.key < $1.key }.compactMap { name, key in
			guard info(forModule: name)?.locked == true, unlock(moduleNamed: name, key: key) else { return nil }
			return name
		}
	}

	// MARK: Reading

	/// A whole chapter in the module's own markup: `reference` ("Genesis 1", "1. Mose 1") is read in the module's
	/// versification with the book names of `EbVersification.locale` and English ones. Nil when the module is not there or not
	/// verse-keyed, is locked, or has no such chapter.
	public func rawChapter(forModule name: String, reference: String) -> EbRawChapter? {
		guard let place = place(of: reference, module: name) else { return nil }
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
		guard let place = place(of: reference, module: name),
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

	/// The plain text of one verse ("John 3:16", "Gen.1.1", or as the reader's locale writes it), the words alone; nil when
	/// the module has none. A verse inside a bridge has the bridge's text.
	public func strippedText(forModule name: String, key: String) -> String? {
		guard let place = place(of: key, module: name),
		      let verses = verseTexts(forModule: name, book: place.book, chapter: place.chapter) else { return nil }
		return verses.first { !$0.title && $0.verse <= place.verse && place.verse <= ($0.lastVerse ?? $0.verse) }?.text
	}

	/// The plain text of each reference in `reference` (separated by white space), in the order given; those the module
	/// has nothing for are left out. Nil when there is no such module.
	public func passage(forModule name: String, reference: String) -> [EbEntry]? {
		guard info(forModule: name) != nil else { return nil }
		return reference.components(separatedBy: .whitespacesAndNewlines).filter { !$0.isEmpty }.compactMap { part in
			guard let text = strippedText(forModule: name, key: part), !text.isEmpty else { return nil }
			return EbEntry(key: EbVersification.referenceString(part), raw: text)
		}
	}

	/// An entry of a dictionary-like module, found as SWORD finds it (case aside; Strong's numbers with or without their
	/// zeros); nil for a Bible or commentary, or a key it does not have.
	public func entry(forModule name: String, key: String) -> EbEntry? {
		guard let entry = (try? EbCall.object({ eb_library_entry(handle, name, key, $0) })) as? [String: Any],
		      let found = entry["key"] as? String, let text = entry["text"] as? String else { return nil }
		return EbEntry(key: found, raw: text)
	}

	/// Where a reference points in the module's versification: the book (OSIS), chapter and verse of its first verse.
	func place(of reference: String, module name: String) -> (book: String, chapter: Int, verse: Int)? {
		let system = info(forModule: name)?.versification
		return Self.firstVerse(of: reference, versification: system)
	}

	static func firstVerse(of reference: String, versification: String?) -> (book: String, chapter: Int, verse: Int)? {
		guard let verse = (try? EbCall.object({ eb_verses(reference, versification, EbVersification.locale, $0) }) as? [[String: Any]])?.first,
		      let book = verse["book"] as? String, let chapter = verse["chapter"] as? Int, let number = verse["verse"] as? Int
		else { return nil }
		return (book, chapter, number)
	}

	// MARK: Dictionaries

	/// Whether the keys have been read this run.
	public func dictionaryKeysLoaded(_ name: String) -> Bool {
		lock.lock()
		defer { lock.unlock() }
		return dictionaryKeysInMemory[name] != nil
	}

	/// Whether the keys can be had at once: always, as eBiblia reads a dictionary's keys in a fraction of a second.
	public func dictionaryKeysCached(_ name: String) -> Bool { true }

	/// Every key of a dictionary, in the module's order, capitalised as the app has always shown them; kept for this run.
	public func dictionaryKeys(_ name: String) -> [String] {
		lock.lock()
		if let keys = dictionaryKeysInMemory[name] { lock.unlock(); return keys }
		lock.unlock()
		guard let table = try? EbCall.table({ eb_library_keys(handle, name, $0) }) else { return [] }
		let keys = (0..<table.rows).map { table.string($0, EB_KEY_TEXT).capitalized }
		lock.lock()
		dictionaryKeysInMemory[name] = keys
		lock.unlock()
		return keys
	}

	/// Gives the memory back (the keys of one dictionary, or all of them).
	public func releaseDictionaryKeys(_ name: String? = nil) {
		lock.lock()
		defer { lock.unlock() }
		if let name { dictionaryKeysInMemory[name] = nil } else { dictionaryKeysInMemory = [:] }
	}

	/// Forgets the keys (the module is being removed); there is no copy kept between runs.
	public func removeDictionaryKeyCache(_ name: String) { releaseDictionaryKeys(name) }

	// MARK: About

	/// The module's About page: its fields as the library works them out.
	public func about(forModule name: String, currentVersion: String? = nil) -> [EbAboutField] {
		Self.aboutFields(from: try? EbCall.object { eb_library_about(handle, name, currentVersion, $0) })
	}

	/// The module's About page: `title` and `text` in the reader's language (`localise`,
	/// `languageName`), and `block` when the text starts a new line. The conf's RTF is already plain text.
	public func aboutFields(forModule name: String, currentVersion: String? = nil) -> [[String: Any]] {
		Self.dictionaries(about(forModule: name, currentVersion: currentVersion))
	}

	static func aboutFields(from json: Any?) -> [EbAboutField] {
		(json as? [[String: Any]] ?? []).compactMap { field in
			guard let title = field["title"] as? String, let kind = (field["kind"] as? String).flatMap(EbAboutField.Kind.init) else { return nil }
			return EbAboutField(title: title, kind: kind, text: field["text"] as? String ?? "", features: field["features"] as? [String] ?? [],
			                    block: field["block"] as? Bool ?? false)
		}
	}

	static func dictionaries(_ fields: [EbAboutField]) -> [[String: Any]] {
		fields.map { field in
			let text: String
			switch field.kind {
			case .plain, .rtf: text = field.text
			case .language: text = languageName(field.text)
			case .features: text = field.features.map { "\u{2022} " + localise($0) }.joined(separator: "\n")
			}
			var entry: [String: Any] = ["title": localise(field.title), "text": text]
			if field.block { entry["block"] = true }
			return entry
		}
	}

	// MARK: Searching

	/// Where a search looks.
	public enum SearchRange: Equatable {
		case all, oldTestament, newTestament
		/// The book of a reference ("John 3" searches John; "Johannes" with German names).
		case book(String)
	}

	/// A verse a search found.
	public struct SearchHit: Equatable {
		/// The book's OSIS id ("John").
		public var book: String
		public var chapter: Int
		/// For a title, the verse it stands before.
		public var verse: Int
		/// The last verse of a bridge, or nil.
		public var lastVerse: Int?
		/// A psalm's canonical title.
		public var title: Bool
		/// The verse as SWORD's search wrote it, in `EbVersification.locale` ("John 3:16", "3 John 1:2").
		public var key: String
	}

	public struct SearchResult: Equatable {
		/// In the module's order.
		public var hits: [SearchHit]
		/// The hits as SWORD's search wrote them.
		public var keys: [String] { hits.map(\.key) }
	}

	/// Whether a Bible or commentary (SWORD's or a USFM Bible) has a current search index.
	public func hasSearchIndex(_ name: String) -> Bool {
		(try? EbCall.object { eb_library_has_index(handle, name, $0) }) as? Bool ?? false
	}

	/// The bytes its current search index takes, or nil when it has none.
	public func searchIndexSize(_ name: String) -> Int64? {
		((try? EbCall.object { eb_library_index_size(handle, name, $0) }) as? NSNumber)?.int64Value
	}

	/// Searches a Bible or commentary with a query as the apps' search sheets write it (&& all, || any, "a phrase", word* a
	/// prefix, lemma:G25 a Strong's number). Its range and keys are read in `versification` (the module's own when nil). Nil
	/// when it fails: no such module, not searchable, or no index (build it first).
	public func search(module name: String, term: String, range: SearchRange = .all, versification: String? = nil) -> SearchResult? {
		let system = versification ?? info(forModule: name)?.versification
		let (kind, book): (Int32, String?)
		switch range {
		case .all: (kind, book) = (EB_RANGE_ALL, nil)
		case .oldTestament: (kind, book) = (EB_RANGE_OLD_TESTAMENT, nil)
		case .newTestament: (kind, book) = (EB_RANGE_NEW_TESTAMENT, nil)
		case .book(let reference):
			guard let first = Self.firstVerse(of: reference, versification: system) else { return nil }
			(kind, book) = (EB_RANGE_BOOK, first.book)
		}
		guard let table = try? EbCall.table({ eb_library_search(handle, name, term, kind, book, $0) }) else { return nil }
		let names = EbVersification.bookNames(system ?? "KJV")
		let hits = (0..<table.rows).map { row -> SearchHit in
			let book = table.string(row, EB_HIT_BOOK)
			let chapter = table.cell(row, EB_HIT_CHAPTER), verse = table.cell(row, EB_HIT_VERSE)
			let last = table.cell(row, EB_HIT_LAST_VERSE)
			return SearchHit(book: book, chapter: chapter, verse: verse, lastVerse: last == 0 ? nil : last,
			                 title: table.cell(row, EB_HIT_TITLE) != 0, key: "\(names[book] ?? book) \(chapter):\(verse)")
		}
		return SearchResult(hits: hits)
	}

	/// Builds the module's search index in place of any it had (seconds: call it off the main thread); `progress` is told
	/// the percentage done, and `cancelled` asked whether to stop (cancelled, nothing is kept). False when it fails.
	@discardableResult
	public func createSearchIndex(_ name: String, progress: ((Int) -> Void)? = nil, cancelled: (() -> Bool)? = nil) -> Bool {
		var last = -1
		let handler = EbProgressHandler(report: { done, total in
			guard total > 0 else { return }
			let percent = Int(min(done, total) * 100 / total)
			if percent != last {
				last = percent
				progress?(percent)
			}
		}, cancelled: cancelled)
		return (try? handler.with { p in try EbCall.json { eb_library_build_index(handle, name, p, $0) } }) != nil
	}

	public func deleteSearchIndex(_ name: String) {
		_ = try? EbCall.json { eb_library_delete_index(handle, name, $0) }
	}

	/// "Did you mean …?": for each word of the query the index lacks, its closest words (at most `limit`).
	public func suggestions(module name: String, query: String, limit: Int = 5) -> [(word: String, candidates: [String])] {
		let found = (try? EbCall.object { eb_library_suggestions(handle, name, query, UInt32(max(limit, 0)), $0) }) as? [[String: Any]] ?? []
		return found.compactMap { item in (item["word"] as? String).map { ($0, item["candidates"] as? [String] ?? []) } }
	}

	/// The query with the closest words put in for those the index lacks, or nil when nothing is to change.
	public func didYouMean(module name: String, query: String) -> String? {
		(try? EbCall.object { eb_library_did_you_mean(handle, name, query, $0) }) as? String
	}
}
