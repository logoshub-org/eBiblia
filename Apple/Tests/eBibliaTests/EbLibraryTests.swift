// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

import Foundation
import XCTest
@testable import eBiblia

/// The apps' API (EbLibrary, EbInstallManager, the versification) on the Mac, with ebsword's fixture modules (public domain, or
/// our own) copied into a temporary library; downloads from a source served through URLSession's own stubbing.
final class EbLibraryTests: XCTestCase {
	private static let repository = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
		.deletingLastPathComponent().deletingLastPathComponent()
	private static let fixtures = repository.appendingPathComponent("crates/ebsword/tests/fixtures")
	private var root: URL!
	private var library: EbLibrary!

	override func setUpWithError() throws {
		EbVersification.locale = nil
		root = FileManager.default.temporaryDirectory.appendingPathComponent("ebiblia-api-\(UUID().uuidString)")
		try FileManager.default.createDirectory(at: root.appendingPathComponent("library"), withIntermediateDirectories: true)
		for folder in ["mods.d", "modules"] {
			try FileManager.default.copyItem(at: Self.fixtures.appendingPathComponent(folder),
			                                 to: root.appendingPathComponent("library/\(folder)"))
		}
		library = try XCTUnwrap(EbLibrary(path: root.appendingPathComponent("library").path, usfmFolder: root.appendingPathComponent("usfm").path,
		                                  indexFolder: root.appendingPathComponent("indexes").path, observesChanges: false))
	}

	override func tearDownWithError() throws {
		library = nil
		EbVersification.locale = nil
		EbLibrary.localise = { $0 }
		EbLibrary.languageName = { $0 }
		try? FileManager.default.removeItem(at: root)
	}

	func testTheModulesAndTheirFacts() throws {
		XCTAssertTrue(library.moduleNames.contains("KJVZip"))
		let kjv = try XCTUnwrap(library.info(forModule: "KJVZip"))
		XCTAssertEqual(kjv.kind, .bible)
		XCTAssertEqual(kjv.type, EbModuleKind.bible.type)
		XCTAssertEqual(kjv.versification, "KJV")
		XCTAssertEqual(kjv.sourceType, "OSIS")
		XCTAssertTrue(kjv.verseKeyed)
		XCTAssertFalse(kjv.encrypted)
		XCTAssertNil(library.info(forModule: "Nope"))
		XCTAssertEqual(library.configEntry("CompressType", module: "KJVZip"), "ZIP")
		XCTAssertNil(library.configEntry("NoSuchKey", module: "KJVZip"))
		XCTAssertEqual(library.modules(of: .bible).map(\.name), library.allModules.filter { $0.kind == .bible }.map(\.name))
		XCTAssertTrue(library.modules(of: .bible).contains { $0.name == "KJVZip" && $0.title.hasPrefix("ebsword test fixture") })
		XCTAssertTrue(library.modules(of: .dictionary).contains { $0.name == "DictZip" })
		XCTAssertEqual(library.allModules.map(\.name), library.allModules.map(\.name).sorted())
	}

	func testChaptersByReferenceInTheLocale() throws {
		let chapter = try XCTUnwrap(library.rawChapter(forModule: "KJVZip", reference: "John 3"))
		XCTAssertEqual(chapter.book, "John")
		XCTAssertEqual(chapter.chapter, 3)
		XCTAssertTrue(try XCTUnwrap(chapter.entries.first { $0.verse == 16 }).text.contains(">loved</w>"))
		XCTAssertEqual(library.rawChapter(forModule: "KJVZip", book: "John", chapter: 3), chapter)
		XCTAssertNil(library.rawChapter(forModule: "KJVZip", reference: "Nope 3"))
		XCTAssertNil(library.rawChapter(forModule: "DictZip", reference: "John 3"))

		EbVersification.locale = "de"
		XCTAssertEqual(library.rawChapter(forModule: "KJVZip", reference: "Johannes 3"), chapter)
		XCTAssertEqual(library.rawChapter(forModule: "KJVZip", reference: "John 3"), chapter, "English names are read in any locale")
	}

	func testPlainTextOfVersesAndPassages() throws {
		XCTAssertTrue(try XCTUnwrap(library.strippedText(forModule: "KJVZip", key: "John 3:16")).hasPrefix("For God so loved the world"))
		XCTAssertEqual(library.strippedText(forModule: "KJVZip", key: "John.3.16"), library.strippedText(forModule: "KJVZip", key: "John 3:16"))
		XCTAssertNil(library.strippedText(forModule: "Nope", key: "John 3:16"))
		let passage = try XCTUnwrap(library.passage(forModule: "KJVZip", reference: "John.3.16 John.3.17"))
		XCTAssertEqual(passage.map(\.key), ["John.3.16", "John.3.17"])
		XCTAssertTrue(passage[1].raw.hasPrefix("For God sent not his Son"))
		XCTAssertNil(library.passage(forModule: "Nope", reference: "John.3.16"))
		let plain = try XCTUnwrap(library.plainChapter(forModule: "KJVZip", reference: "John 3"))
		XCTAssertEqual(plain.entries.first { $0.verse == 16 }?.text, library.strippedText(forModule: "KJVZip", key: "John 3:16"))
		XCTAssertFalse(plain.entries.contains { $0.text.contains("<") })
	}

	func testDictionaries() throws {
		XCTAssertFalse(library.dictionaryKeysLoaded("DictZip"))
		let keys = library.dictionaryKeys("DictZip")
		XCTAssertFalse(keys.isEmpty)
		XCTAssertEqual(keys, keys.map(\.capitalized))
		XCTAssertTrue(library.dictionaryKeysLoaded("DictZip"))
		let entry = try XCTUnwrap(library.entry(forModule: "DictZip", key: keys[0].lowercased()))
		XCTAssertEqual(entry.key.lowercased(), keys[0].lowercased())
		XCTAssertFalse(entry.raw.isEmpty)
		XCTAssertNil(library.entry(forModule: "KJVZip", key: "John 3:16"))
		library.releaseDictionaryKeys("DictZip")
		XCTAssertFalse(library.dictionaryKeysLoaded("DictZip"))
	}

	func testTextsForTheReader() throws {
		// encoded text: its magic, and its text (UTF-16LE) holding the verse; ScriptureViewer's decoder reads the rest
		func holds(_ data: Data, _ words: String) -> Bool {
			data.range(of: words.data(using: .utf16LittleEndian)!) != nil
		}
		let plain = try XCTUnwrap(library.text(forModule: "KJVZip", book: "John", chapter: 3, options: []))
		XCTAssertEqual(plain.prefix(4), Data("EBTX".utf8))
		XCTAssertTrue(holds(plain, "For God so loved the world"))
		let strongs = try XCTUnwrap(library.text(forModule: "KJVZip", book: "John", chapter: 3, options: [.headings, .strongs]))
		XCTAssertNotEqual(strongs, plain)
		XCTAssertNil(library.text(forModule: "KJVZip", book: "Gen", chapter: 51, options: []))
		XCTAssertNil(library.text(forModule: "DictZip", book: "Gen", chapter: 1, options: []))
		XCTAssertNil(library.text(forModule: "Nope", book: "Gen", chapter: 1, options: []))
		// by a reference, as the reader names a chapter or a verse
		XCTAssertEqual(library.text(forModule: "KJVZip", reference: "John 3", options: []), plain)
		XCTAssertNil(library.text(forModule: "KJVZip", reference: "Nowhere 3", options: []))
		XCTAssertEqual(library.verseText(forModule: "KJVZip", reference: "John 3:16", options: []),
		               library.verseText(forModule: "KJVZip", book: "John", chapter: 3, verse: 16, options: []))
		XCTAssertNil(library.commentaryText(forModule: "KJVZip", reference: "Nowhere 1", verse: 1))

		let verse = try XCTUnwrap(library.verseText(forModule: "KJVZip", book: "John", chapter: 3, verse: 16, options: []))
		XCTAssertTrue(holds(verse, "For God so loved the world"))
		XCTAssertFalse(holds(verse, "Nicodemus"))
		let key = try XCTUnwrap(library.dictionaryKeys("DictZip").first)
		XCTAssertEqual(try XCTUnwrap(library.entryText(forModule: "DictZip", key: key)).prefix(4), Data("EBTX".utf8))
		XCTAssertNil(library.entryText(forModule: "DictZip", key: "no such entry at all"))
		XCTAssertNil(library.commentaryText(forModule: "KJVZip", book: "Nope", chapter: 1, verse: 1))
		XCTAssertNil(library.usfmBible(named: "KJVZip"))
	}

	func testParatextVersifications() throws {
		XCTAssertEqual(EbVersification.paratextSystems.map(\.name),
		               ["Original", "Septuagint", "Vulgate", "English", "Russian Protestant", "Russian Orthodox"])
		let english = try XCTUnwrap(EbVersification.paratextSystem("eng"))
		XCTAssertEqual(english.name, "English")
		XCTAssertEqual(english.books.first?.osis, "Gen")
		XCTAssertEqual(english.books.first?.versesPerChapter.first, 31)
		XCTAssertEqual(english.mappings.count, 269)
		XCTAssertNil(english.source)
		XCTAssertNil(EbVersification.paratextSystem("KJV"))
	}

	func testLockedModules() throws {
		XCTAssertTrue(library.isEncrypted("KJVLocked"))
		XCTAssertFalse(library.isLocked(module: "KJVLocked"), "the fixture's conf has its key")
		XCTAssertTrue(library.unlock(moduleNamed: "KJVLocked", key: nil))
		XCTAssertTrue(library.isLocked(module: "KJVLocked"))
		XCTAssertNil(library.rawChapter(forModule: "KJVLocked", reference: "Genesis 1"))
		XCTAssertEqual(library.adoptCipherKeys(["KJVLocked": "TestKey-123", "KJVZip": "x", "Nope": "y"]), ["KJVLocked"])
		XCTAssertFalse(library.isLocked(module: "KJVLocked"))
		XCTAssertNotNil(library.rawChapter(forModule: "KJVLocked", reference: "Genesis 1"))
		XCTAssertFalse(library.unlock(moduleNamed: "KJVZip", key: "x"), "not enciphered")
	}

	func testTheAboutPage() throws {
		let fields = library.about(forModule: "KJVZip", currentVersion: "9.9")
		XCTAssertEqual(fields.first?.title, "AboutModuleName")
		XCTAssertEqual(fields.first?.text, "KJVZip")
		XCTAssertTrue(fields.contains { $0.title == "AboutModuleCurrentVersion" && $0.text == "9.9" })
		EbLibrary.localise = { "[\($0)]" }
		EbLibrary.languageName = { $0 == "en" ? "English" : $0 }
		let dictionaries = library.aboutFields(forModule: "KJVZip")
		XCTAssertEqual(dictionaries.first?["title"] as? String, "[AboutModuleName]")
		XCTAssertEqual(dictionaries.first?["text"] as? String, "KJVZip")
		if let language = fields.first(where: { $0.kind == .language }) {
			XCTAssertEqual(dictionaries.first { $0["title"] as? String == "[\(language.title)]" }?["text"] as? String,
			               EbLibrary.languageName(language.text))
		}
		XCTAssertTrue(library.aboutFields(forModule: "Nope").isEmpty)
	}

	func testTheSearch() throws {
		XCTAssertFalse(library.hasSearchIndex("KJVZip"))
		XCTAssertNil(library.searchIndexSize("KJVZip"))
		XCTAssertNil(library.search(module: "KJVZip", term: "God"), "no index yet")
		XCTAssertFalse(library.createSearchIndex("KJVZip", cancelled: { true }))
		XCTAssertFalse(library.hasSearchIndex("KJVZip"))
		var percents: [Int] = []
		XCTAssertTrue(library.createSearchIndex("KJVZip", progress: { percents.append($0) }))
		XCTAssertEqual(percents.last, 100)
		XCTAssertEqual(percents, percents.sorted())
		XCTAssertTrue(library.hasSearchIndex("KJVZip"))
		XCTAssertGreaterThan(library.searchIndexSize("KJVZip") ?? 0, 1000)

		let found = try XCTUnwrap(library.search(module: "KJVZip", term: "\"God so loved\""))
		XCTAssertEqual(found.keys, ["John 3:16"])
		XCTAssertEqual(found.hits.first?.book, "John")
		XCTAssertEqual(found.hits.first?.title, false)
		let inJohn = try XCTUnwrap(library.search(module: "KJVZip", term: "God", range: .book("John 3")))
		XCTAssertFalse(inJohn.keys.isEmpty)
		XCTAssertTrue(inJohn.hits.allSatisfy { $0.book == "John" })
		let newTestament = try XCTUnwrap(library.search(module: "KJVZip", term: "beginning", range: .newTestament))
		XCTAssertFalse(newTestament.hits.contains { $0.book == "Gen" })
		XCTAssertNil(library.search(module: "KJVZip", term: "God", range: .book("Nope")))

		EbVersification.locale = "de"
		XCTAssertEqual(library.search(module: "KJVZip", term: "\"God so loved\"")?.keys, ["Johannes 3:16"])
		XCTAssertEqual(library.search(module: "KJVZip", term: "God", range: .book("Johannes"))?.keys.count, inJohn.keys.count)
		EbVersification.locale = nil

		XCTAssertEqual(library.didYouMean(module: "KJVZip", query: "God so lovedd"), "God || so || loved")
		XCTAssertTrue(library.suggestions(module: "KJVZip", query: "lovedd").first?.candidates.contains("loved") ?? false)
		library.deleteSearchIndex("KJVZip")
		XCTAssertFalse(library.hasSearchIndex("KJVZip"))
	}

	func testVersificationAndReferences() throws {
		let books = EbVersification.books("KJV")
		XCTAssertEqual(books.count, 66)
		XCTAssertEqual(books.first?.osis, "Gen")
		XCTAssertEqual(books.first?.chapters, 50)
		XCTAssertEqual(books.first { $0.osis == "3John" }?.name, "III John")
		XCTAssertEqual(books.first { $0.osis == "3John" }?.displayName, "3 John")
		XCTAssertTrue(books.first { $0.osis == "Matt" }?.newTestament ?? false)
		XCTAssertTrue(EbVersification.systems.contains("NRSV"))
		XCTAssertEqual(EbVersification.verseReferences(forPassage: "III John 2", versification: "KJV"), ["3 John 1:2"])
		XCTAssertEqual(EbVersification.verseReferences(forPassage: "Gen 4:25-26", versification: "KJV"), ["Genesis 4:25", "Genesis 4:26"])
		XCTAssertEqual(EbVersification.referenceString("III John 1:1"), "3 John 1:1")
		XCTAssertEqual(EbVersification.locales.first?.name, "en")

		XCTAssertEqual(EbVersification.chooseLocale(preferredLanguages: ["de-AT", "en"]), "de")
		XCTAssertEqual(EbVersification.locale, "de")
		XCTAssertEqual(EbVersification.englishBookName("1. Mose"), "Genesis")
		XCTAssertEqual(EbVersification.englishBookName("Nothing"), "Nothing")
		XCTAssertEqual(EbVersification.books("KJV").first?.name, "1. Mose")
		XCTAssertEqual(EbVersification.verseReferences(forPassage: "Joh 3:16", versification: "KJV"), ["Johannes 3:16"])
		XCTAssertEqual(EbVersification.chooseLocale(preferredLanguages: ["xx"]), "en")
		XCTAssertNil(EbVersification.locale)
		XCTAssertEqual(EbVersification.books("KJV").first?.name, "Genesis")
	}

	// ---- Downloads, from a source served through URLSession's stubbing

	final class Served: URLProtocol {
		nonisolated(unsafe) static var files: [String: Data] = [:]

		override class func canInit(with request: URLRequest) -> Bool { true }
		override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
		override func startLoading() {
			let body = Self.files[request.url!.absoluteString]
			let answer = HTTPURLResponse(url: request.url!, statusCode: body == nil ? 404 : 200, httpVersion: "HTTP/1.1",
			                             headerFields: ["Content-Length": "\(body?.count ?? 0)"])!
			client?.urlProtocol(self, didReceive: answer, cacheStoragePolicy: .notAllowed)
			if let body, request.httpMethod != "HEAD" { client?.urlProtocol(self, didLoad: body) }
			client?.urlProtocolDidFinishLoading(self)
		}
		override func stopLoading() {}
	}

	/// The source `https://example.org/sword/`: the fixtures' confs as mods.d.tar.gz, and KJVZip's files with a listing of
	/// them (no package, so they are fetched one by one).
	private func serveSource() throws {
		var tar = Data()
		for file in try FileManager.default.contentsOfDirectory(atPath: Self.fixtures.appendingPathComponent("mods.d").path).sorted()
		where file.hasSuffix(".conf") {
			tar += Tar.entry(name: "mods.d/\(file)", body: try Data(contentsOf: Self.fixtures.appendingPathComponent("mods.d/\(file)")))
		}
		tar += Data(count: 1024)
		var files = ["https://example.org/sword/mods.d.tar.gz": try Tar.gzip(tar)]
		let folder = Self.fixtures.appendingPathComponent("modules/texts/kjvzip")
		var listing = "<html><body><pre>"
		for file in try FileManager.default.contentsOfDirectory(atPath: folder.path).sorted() {
			let body = try Data(contentsOf: folder.appendingPathComponent(file))
			files["https://example.org/sword/modules/texts/kjvzip/\(file)"] = body
			listing += "<a href=\"\(file)\">\(file)</a>  02-Dec-2026 10:00  \(body.count)\n"
		}
		files["https://example.org/sword/modules/texts/kjvzip/"] = Data((listing + "</pre></body></html>").utf8)
		Served.files = files
	}

	func testDownloadsFromASource() throws {
		try serveSource()
		let configuration = URLSessionConfiguration.ephemeral
		configuration.protocolClasses = [Served.self]
		var statuses: [(UInt, UInt)] = []
		let installer = try XCTUnwrap(EbInstallManager(directory: root.appendingPathComponent("installer").path,
		                                               fetcher: URLSessionFetcher(configuration: configuration),
		                                               status: { _, total, done in statuses.append((total, done)) }))
		XCTAssertFalse(installer.sources.isEmpty, "the default sources")
		let source = EbInstallManager.Source(caption: "Test", type: "HTTPS", host: "example.org", directory: "/sword/", uid: "test",
		                                     packagePreference: false)
		XCTAssertTrue(installer.add(source))
		XCTAssertFalse(installer.add(source))
		XCTAssertEqual(installer.sources.first { $0.caption == "Test" }?.host, "example.org")

		XCTAssertEqual(installer.refresh(sourceCaption: "Test"), EbInstallManager.refused, "nothing fetched before the disclaimer")
		installer.confirmDisclaimer()
		XCTAssertEqual(installer.refresh(sourceCaption: "Test"), 0)
		XCTAssertEqual(statuses.last.map { $0.0 == $0.1 }, true)

		let empty = root.appendingPathComponent("empty")
		try FileManager.default.createDirectory(at: empty.appendingPathComponent("mods.d"), withIntermediateDirectories: true)
		let target = try XCTUnwrap(EbLibrary(path: empty.path, observesChanges: false))
		let offered = installer.modules(sourceCaption: "Test", comparedWith: target)
		let kjv = try XCTUnwrap(offered.first { $0.name == "KJVZip" })
		XCTAssertEqual(kjv.status, .new)
		XCTAssertEqual(kjv.info.kind, .bible)
		XCTAssertNil(kjv.info.category)
		XCTAssertEqual(kjv.category, "Biblical Texts", "with no Category, the type, as SWORD gave it")
		XCTAssertEqual(installer.modules(sourceCaption: "Test", comparedWith: library).first { $0.name == "KJVZip" }?.status, .same)

		let facts = installer.withRemoteFacts(module: "KJVZip", sourceCaption: "Test", library: target) {
			(markup: $0.config("SourceType"), compress: $0.config("CompressType"), locked: $0.locked)
		}
		XCTAssertEqual(facts?.markup, "OSIS")
		XCTAssertEqual(facts?.compress, "ZIP")
		XCTAssertEqual(facts?.locked, false)
		XCTAssertNil(installer.withRemoteFacts(module: "Nope", sourceCaption: "Test", library: target) { $0.info })
		XCTAssertEqual(installer.aboutFields(forRemoteModule: "KJVZip", sourceCaption: "Test", currentVersion: nil).first?["text"] as? String, "KJVZip")

		XCTAssertEqual(installer.install(module: "KJVZip", sourceCaption: "Test", into: target), 0)
		XCTAssertTrue(try XCTUnwrap(target.strippedText(forModule: "KJVZip", key: "John 3:16")).hasPrefix("For God so loved"))
		XCTAssertEqual(installer.modules(sourceCaption: "Test", comparedWith: target).first { $0.name == "KJVZip" }?.status, .same)
		XCTAssertNotEqual(installer.install(module: "Nope", sourceCaption: "Test", into: target), 0)
		XCTAssertEqual(installer.uninstall(module: "KJVZip", from: target), 0)
		XCTAssertNil(target.info(forModule: "KJVZip"))

		XCTAssertTrue(installer.remove(caption: "Test"))
		XCTAssertFalse(installer.remove(caption: "Test"))
		XCTAssertEqual(installer.refresh(sourceCaption: "Missing"), -10, "SWORD's code for a source it does not have")
		XCTAssertFalse(EbInstallManager.usfmRepositories().isEmpty)
	}
}

/// A tar archive's entries and gzip, written by hand for the test source (POSIX ustar; RFC 1952 over Foundation's raw DEFLATE).
enum Tar {
	static func entry(name: String, body: Data) -> Data {
		var header = [UInt8](repeating: 0, count: 512)
		func put(_ text: String, at offset: Int) { for (i, byte) in text.utf8.enumerated() { header[offset + i] = byte } }
		put(name, at: 0)
		put("0000644", at: 100)
		put("0000000", at: 108)
		put("0000000", at: 116)
		put(String(format: "%011o", body.count), at: 124)
		put(String(format: "%011o", 1_764_000_000), at: 136)
		put("        ", at: 148)
		put("0", at: 156)
		put("ustar", at: 257)
		put("00", at: 263)
		put(String(format: "%06o", header.reduce(0) { $0 + Int($1) }), at: 148)
		header[154] = 0
		var entry = Data(header) + body
		entry += Data(count: (512 - body.count % 512) % 512)
		return entry
	}

	static func gzip(_ data: Data) throws -> Data {
		let deflated = try (data as NSData).compressed(using: .zlib) as Data
		var out = Data([0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3]) + deflated
		for value in [crc32(data), UInt32(truncatingIfNeeded: data.count)] {
			out += Data([UInt8(value & 0xff), UInt8(value >> 8 & 0xff), UInt8(value >> 16 & 0xff), UInt8(value >> 24)])
		}
		return out
	}

	static func crc32(_ data: Data) -> UInt32 {
		var crc: UInt32 = 0xffff_ffff
		for byte in data {
			crc ^= UInt32(byte)
			for _ in 0..<8 { crc = crc & 1 == 1 ? (crc >> 1) ^ 0xedb8_8320 : crc >> 1 }
		}
		return ~crc
	}
}
