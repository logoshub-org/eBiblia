// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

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
		XCTAssertEqual(library.modules(of: .bible), library.modules.filter { $0.kind == .bible })
		XCTAssertTrue(library.modules(of: .bible).contains { $0.name == "KJVZip" && $0.title.hasPrefix("ebsword test fixture") })
		XCTAssertTrue(library.modules(of: .dictionary).contains { $0.name == "DictZip" })
		XCTAssertEqual(library.moduleNames, library.moduleNames.sorted())
		XCTAssertEqual(kjv.language, "en")
		XCTAssertFalse(kjv.readingPlan)
		XCTAssertNil(kjv.installSize)
		XCTAssertEqual(library.modules(withFeature: "GreekDef"), [])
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
		let passage = try XCTUnwrap(library.passage(forModule: "KJVZip", reference: "John.3.16 John.3.17"))
		XCTAssertEqual(passage.map(\.verse.text), ["John 3:16", "John 3:17"])
		XCTAssertEqual(passage[0].verse.osis, "John.3.16")
		XCTAssertTrue(passage[0].text.hasPrefix("For God so loved the world"))
		XCTAssertTrue(passage[1].text.hasPrefix("For God sent not his Son"))
		XCTAssertEqual(library.passage(forModule: "KJVZip", reference: "Jn 3:16-17"), passage)
		XCTAssertEqual(library.passage(forModule: "KJVZip", reference: "3:16-17", from: "John 1"), passage)
		XCTAssertEqual(library.passage(forModule: "KJVZip", reference: "3:16-17"), [])
		XCTAssertEqual(library.passage(forModule: "KJVZip", reference: "John 3", limit: 2)?.map(\.verse.verse), [1, 2])
		XCTAssertNil(library.passage(forModule: "Nope", reference: "John.3.16"))
		XCTAssertNil(library.passage(forModule: "DictZip", reference: "John.3.16"))
		let plain = try XCTUnwrap(library.plainChapter(forModule: "KJVZip", reference: "John 3"))
		XCTAssertEqual(plain.entries.first { $0.verse == 16 }?.text, passage[0].text)
		XCTAssertFalse(plain.entries.contains { $0.text.contains("<") })
	}

	func testDictionaries() throws {
		let keys = library.dictionaryKeys("DictZip")
		XCTAssertTrue(keys.contains("Love"), "shown as a word")
		XCTAssertTrue(keys.contains("G0026"), "a number as it is")
		XCTAssertEqual(library.dictionaryKeys("DictZip", matching: "lov"), ["Love"])
		XCTAssertEqual(library.dictionaryKeys("Nope"), [])
		let entry = try XCTUnwrap(library.entry(forModule: "DictZip", key: "Love"))
		XCTAssertEqual(entry.key, "LOVE", "as the module writes it")
		XCTAssertFalse(entry.raw.isEmpty)
		XCTAssertNil(library.entry(forModule: "KJVZip", key: "John 3:16"))
	}

	func testLexicons() throws {
		XCTAssertNotNil(library.keyMeaning("G0026", module: "DictZip"))
		XCTAssertNil(library.keyMeaning("Love", module: "DictZip"))
		// the fixture's dictionary declares no lexicon's feature: it is looked in when the app prefers it
		let none = try XCTUnwrap(library.lexicon(for: "strong:G26"))
		XCTAssertEqual(none, EbLexiconEntry(title: "G26", feature: "GreekDef", modules: [], module: nil, key: nil))
		let found = try XCTUnwrap(library.lexicon(for: "strong:G26", preferring: ["Nope", "DictZip"]))
		XCTAssertEqual(found, EbLexiconEntry(title: "G26", feature: "GreekDef", modules: ["DictZip"], module: "DictZip", key: "G0026"))
		XCTAssertNotNil(library.entryText(forModule: "DictZip", key: "G0026"))
		XCTAssertNil(try XCTUnwrap(library.lexicon(for: "strongMorph:TH8799")).feature)
		XCTAssertNil(library.lexicon(for: ""))
	}

	func testTheStudyResolver() throws {
		let context = EbTapContext(offset: 0)
		// a Strong's number: no lexicon of the kind, then the one the reader chose, with its search link
		let number = EbTapTarget(kind: .strongs, key: "G26", context: context)
		XCTAssertEqual(library.study(number), EbStudyAnswer(title: "G26", text: EbScriptureText(text: "No Greek Strong's lexicon is installed."), link: nil))
		let german = EbStudySettings(words: EbStudyWords(noGreekStrongsLexicon: "Kein griechisches Lexikon"))
		XCTAssertEqual(library.study(number, settings: german)?.text?.text, "Kein griechisches Lexikon")
		let chosen = try XCTUnwrap(library.study(number, settings: EbStudySettings(lexicons: EbStudyLexicons(strongsGreek: ["DictZip"]))))
		let entry = try XCTUnwrap(chosen.text)
		XCTAssertTrue(entry.text.hasSuffix("\n\nFind all occurrences"))
		XCTAssertEqual(entry.spans.last?.attribute, .link(target: "search://G26"))

		// a tap in the reader's text, as it came
		let strongs = try XCTUnwrap(library.text(forModule: "KJVZip", book: "John", chapter: 3, options: [.strongs]))
		let marker = try XCTUnwrap(strongs.spans.first { if case .strongs = $0.attribute { return true } else { return false } })
		let tapped = try XCTUnwrap(strongs.tapTarget(atUTF16Offset: marker.start))
		XCTAssertEqual(tapped.kind, .strongs)
		XCTAssertEqual(library.study(tapped)?.title, tapped.key)

		// a reference: its verses, each a link to it; or, for a reading plan, the link alone
		let reference = EbTapTarget(kind: .scripture, key: "John 3:16", context: context)
		let kjv = EbStudySettings(bible: "KJVZip")
		let verses = try XCTUnwrap(library.study(reference, settings: kjv)?.text)
		XCTAssertTrue(verses.text.hasPrefix("John 3:16: For God so loved the world"))
		XCTAssertEqual(verses.spans.first?.attribute, .link(target: "bible:///John%203:16"))
		XCTAssertNil(library.study(reference), "no Bible to read it in")
		XCTAssertEqual(library.study(reference, settings: EbStudySettings(bible: "KJVZip", opensBible: true)),
		               EbStudyAnswer(title: "", text: nil, link: "bible:///John%203:16"))
		XCTAssertEqual(library.study(EbTapTarget(kind: .link, key: "https://example.org", context: context))?.link, "https://example.org")
		XCTAssertNil(library.study(EbTapTarget(kind: .verse, key: "16", context: context)))
		XCTAssertNil(library.studyCommentary(forModule: "Nope", book: "John", chapter: 3, verse: 16))
	}

	func testChaptersAReferenceNames() throws {
		EbVersification.locale = "de"
		XCTAssertEqual(library.chapters(inModule: "KJVZip", reference: "Genesis 49-50; 2. Mose 1:3").map(\.text),
		               ["1. Mose 49", "1. Mose 50", "2. Mose 1"])
		XCTAssertEqual(library.chapters(inModule: "DictZip", reference: "Genesis 1"), [])
		XCTAssertEqual(library.readingChapters(forPlan: "DictZip", key: "Love", bible: "KJVZip"), [], "an entry that names none")
		XCTAssertNil(library.readingChapters(forPlan: "Nope", key: "01.01", bible: "KJVZip"))
	}

	/// A reading plan's day, stepped through as the Bible tab reads it (PocketSword's EBReadingPlanTests).
	func testAReadingDay() throws {
		XCTAssertNil(EbReadingDay(chapters: []), "a day needs a chapter")
		var day = try XCTUnwrap(EbReadingDay(chapters: library.chapters(inModule: "KJVZip", reference: "Genesis 4-5; Ps 7")))
		// a chapter can be made by hand, the same value as the library's
		XCTAssertEqual(day.chapters.last, EbWorkChapter(book: "Ps", chapter: 7, lastVerse: 17, text: "Psalms 7", englishText: "Psalms 7"))
		XCTAssertEqual(day.current.text, "Genesis 4")
		XCTAssertFalse(day.canGoPrevious)
		XCTAssertNil(day.moveToPrevious())
		XCTAssertEqual(day.moveToNext()?.text, "Genesis 5")
		XCTAssertEqual(day.moveToNext()?.text, "Psalms 7")
		XCTAssertFalse(day.canGoNext)
		XCTAssertNil(day.moveToNext())
		XCTAssertEqual(day.moveToPrevious()?.text, "Genesis 5")
		XCTAssertEqual(day.move(to: 0)?.text, "Genesis 4")
		XCTAssertNil(day.move(to: 3))
		XCTAssertNil(day.move(to: -1))

		// a link in the day starts it at its chapter; asking does not move the day
		XCTAssertEqual(day.position(ofBook: "Ps", chapter: 7), 2)
		XCTAssertNil(day.position(ofBook: "Gen", chapter: 6), "not one of the day's chapters")
		XCTAssertTrue(day.includes(book: "Gen", chapter: 5))
		XCTAssertFalse(day.includes(book: "Ps", chapter: 8))
		XCTAssertEqual(day.index, 0)

		// it can be ticked only once the last chapter is read to its end
		XCTAssertTrue(day.currentChapterEndReached())
		XCTAssertFalse(day.currentChapterEndReached(), "only the first time counts")
		XCTAssertTrue(day.hasReachedEnd(ofChapterAt: 0))
		XCTAssertFalse(day.canComplete)
		_ = day.move(to: 2)
		XCTAssertTrue(day.currentChapterEndReached())
		XCTAssertTrue(day.canComplete)
	}

	func testWhatAWorkIs() throws {
		let kjv = try XCTUnwrap(library.work(named: "KJVZip"))
		XCTAssertFalse(kjv.isUsfm)
		XCTAssertEqual(kjv.shortName, "KJVZip")
		XCTAssertEqual(kjv.title, library.info(forModule: "KJVZip")?.title)
		XCTAssertNil(library.work(named: "Nope"))
	}

	func testLanguages() {
		XCTAssertEqual(["deu", "srp_latn", "iw", "xyzzy"].map(EbLanguage.code), ["de", "sr-Latn", "he", "xyzzy"])
		let german = Locale(identifier: "de")
		XCTAssertEqual(EbLanguage.name("deu", in: german), "Deutsch")
		XCTAssertEqual(EbLanguage.name("sr-Cyrl", in: Locale(identifier: "en")), "Serbian (Cyrillic)")
		XCTAssertEqual(EbLanguage.name("aab", in: german), "Alumu-Tesu", "a language the system does not know")
		XCTAssertEqual(EbLanguage.name("xyzzy", in: german), "xyzzy")
		XCTAssertEqual(EbLanguage.ownName("ell"), "Ελληνικά")
		XCTAssertNil(EbLanguage.ownName("aab"))
	}

	func testTextsForTheReader() throws {
		let plain = try XCTUnwrap(library.text(forModule: "KJVZip", book: "John", chapter: 3, options: []))
		XCTAssertTrue(plain.text.contains("For God so loved the world"))
		XCTAssertEqual(plain.identity, EbPassageIdentity(work: "KJVZip", versification: "KJV", book: "John", chapter: 3))
		XCTAssertEqual(plain.verseRange(containing: 16).flatMap { plain.substring(utf16Start: $0.start, length: 2) }, "16")
		let strongs = try XCTUnwrap(library.text(forModule: "KJVZip", book: "John", chapter: 3, options: [.headings, .strongs]))
		XCTAssertNotEqual(strongs, plain)
		XCTAssertTrue(strongs.spans.contains { if case .strongs = $0.attribute { return true } else { return false } })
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
		XCTAssertTrue(verse.text.contains("For God so loved the world"))
		XCTAssertFalse(verse.text.contains("Nicodemus"))
		let key = try XCTUnwrap(library.dictionaryKeys("DictZip").first)
		XCTAssertFalse(try XCTUnwrap(library.entryText(forModule: "DictZip", key: key)).text.isEmpty)
		XCTAssertNil(library.entryText(forModule: "DictZip", key: "no such entry at all"))
		XCTAssertNil(library.commentaryText(forModule: "KJVZip", book: "Nope", chapter: 1, verse: 1))
		XCTAssertNil(library.usfmBible(named: "KJVZip"))
	}

	func testSteppingAndWhatAReferenceNames() throws {
		let next = try XCTUnwrap(library.step(inModule: "KJVZip", from: "2 John 1:3", by: 1))
		XCTAssertEqual(next, EbWorkChapter(book: "3John", chapter: 1, lastVerse: 14, text: "3 John 1", englishText: "3 John 1"))
		XCTAssertNil(library.step(inModule: "KJVZip", from: "Genesis 1", by: -1))
		XCTAssertNil(library.step(inModule: "KJVZip", from: "Revelation 22", by: 1))
		XCTAssertNil(library.step(inModule: "DictZip", from: "Genesis 1", by: 1))
		XCTAssertNil(library.step(inModule: "Nope", from: "Genesis 1", by: 1))
		EbVersification.locale = "de"
		let before = try XCTUnwrap(library.step(inModule: "KJVZip", from: "2. Mose 1", by: -1))
		XCTAssertEqual([before.text, before.englishText], ["1. Mose 50", "Genesis 50"])

		XCTAssertEqual(EbVersification.reference("Genesis 3:1-5"),
		               EbReference(book: "Gen", name: "1. Mose", englishName: "Genesis", chapter: 3, verse: 1, lastVerse: 5))
		EbVersification.locale = nil
		XCTAssertEqual(EbVersification.reference("III John"), EbReference(book: "3John", name: "3 John", englishName: "3 John"))
		XCTAssertNil(EbVersification.reference("Nothing 1"))

		// as the readers show a reference (PocketSword's EBReaderTests)
		XCTAssertEqual(EbVersification.titleReference("1 Corinthians 3:16"), "1 Cor 3:16")
		XCTAssertEqual(EbVersification.titleReference("1. Mose 3:1"), "1. Mos 3:1")
		XCTAssertEqual(EbVersification.titleReference("Song of Solomon 2:3"), "Son 2:3")
		XCTAssertEqual(EbVersification.titleReference("PocketSword"), "PocketSword")
		XCTAssertEqual(EbVersification.copyReferenceLine(chapter: "3 John 1", firstVerse: 2, lastVerse: 4, module: "KJV"), "3 John 1:2\u{2013}4 KJV")
		XCTAssertEqual(EbVersification.copyReferenceLine(chapter: "John 3", firstVerse: 1, lastVerse: 1, module: nil), "John 3:1")

		// a book's name in full, in the locale
		EbVersification.locale = "fr"
		XCTAssertNotNil(library.text(forModule: "KJVZip", reference: "Jean 3", options: []))
		XCTAssertEqual(EbVersification.verses(inReference: "Psaumes 1:1").map(\.text), ["Psaumes 1:1"])
	}

	func testLockedModules() throws {
		let locked = { self.library.info(forModule: "KJVLocked")?.locked }
		XCTAssertEqual(library.info(forModule: "KJVLocked")?.encrypted, true)
		XCTAssertEqual(locked(), false, "the fixture's conf has its key")
		XCTAssertTrue(library.setCipherKey(nil, module: "KJVLocked"))
		XCTAssertEqual(locked(), true)
		XCTAssertNil(library.rawChapter(forModule: "KJVLocked", reference: "Genesis 1"))
		XCTAssertEqual(library.adoptCipherKeys(["KJVLocked": "TestKey-123", "KJVZip": "x", "Nope": "y"]), ["KJVLocked"])
		XCTAssertEqual(locked(), false)
		XCTAssertNotNil(library.rawChapter(forModule: "KJVLocked", reference: "Genesis 1"))
		XCTAssertFalse(library.setCipherKey("x", module: "KJVZip"), "not enciphered")
	}

	func testTheAboutPage() throws {
		let fields = library.about(forModule: "KJVZip", currentVersion: "9.9")
		XCTAssertEqual(fields.first?.title, "AboutModuleName")
		XCTAssertEqual(fields.first?.text, "KJVZip")
		XCTAssertTrue(fields.contains { $0.title == "AboutModuleCurrentVersion" && $0.text == "9.9" })
		XCTAssertEqual(fields.first { $0.kind == .language }?.text, "en")
		XCTAssertTrue(library.about(forModule: "Nope").isEmpty)
	}

	func testTheSearch() throws {
		XCTAssertFalse(library.hasSearchIndex("KJVZip"))
		XCTAssertNil(library.searchIndexSize("KJVZip"))
		XCTAssertNil(library.search(module: "KJVZip", for: EbSearch("God")), "no index yet")
		XCTAssertEqual(library.createSearchIndex("KJVZip", cancelled: { true }), EB_ERR_CANCELLED)
		XCTAssertFalse(library.hasSearchIndex("KJVZip"))
		var percents: [Int] = []
		XCTAssertEqual(library.createSearchIndex("KJVZip", progress: { percents.append($0) }), EB_OK)
		XCTAssertEqual(percents.last, 100)
		XCTAssertEqual(percents, percents.sorted())
		XCTAssertTrue(library.hasSearchIndex("KJVZip"))
		XCTAssertGreaterThan(library.searchIndexSize("KJVZip") ?? 0, 1000)

		func found(_ search: EbSearch, in range: EbSearchRange = .all) -> [String]? {
			library.search(module: "KJVZip", for: search, in: range)?.map(\.text)
		}
		XCTAssertEqual(library.search(module: "KJVZip", for: EbSearch("God so loved", words: .phrase)),
		               [EbSearchHit(book: "John", chapter: 3, verse: 16, lastVerse: nil, title: false, text: "John 3:16", englishText: "John 3:16")])
		XCTAssertEqual(found(EbSearch("\"God so loved\"")), ["John 3:16"])
		XCTAssertEqual(found(EbSearch("Nicodemus Eden")), [])
		XCTAssertEqual(found(EbSearch("Nicodemus Eden", words: .any))?.count, 6)
		XCTAssertEqual(found(EbSearch("nicodem", wordStarts: true)), ["John 3:1", "John 3:4", "John 3:9"])
		XCTAssertEqual(found(EbSearch("G25", strongs: true)), ["John 3:16", "John 3:19", "John 3:35"])
		XCTAssertEqual(found(EbSearch("")), [])
		let inJohn = try XCTUnwrap(library.search(module: "KJVZip", for: EbSearch("God"), in: .book("John 3")))
		XCTAssertFalse(inJohn.isEmpty)
		XCTAssertTrue(inJohn.allSatisfy { $0.book == "John" })
		let newTestament = try XCTUnwrap(library.search(module: "KJVZip", for: EbSearch("beginning"), in: .newTestament))
		XCTAssertFalse(newTestament.contains { $0.book == "Gen" })
		XCTAssertNil(library.search(module: "KJVZip", for: EbSearch("God"), in: .book("Nope")))

		EbVersification.locale = "de"
		let german = library.search(module: "KJVZip", for: EbSearch("\"God so loved\""))?.first
		XCTAssertEqual(german?.text, "Johannes 3:16")
		XCTAssertEqual(german?.englishText, "John 3:16")
		XCTAssertEqual(found(EbSearch("God"), in: .book("Johannes"))?.count, inJohn.count)
		EbVersification.locale = nil

		XCTAssertEqual(library.didYouMean(module: "KJVZip", for: EbSearch("God so lovedd")), "God so loved")
		XCTAssertNil(library.didYouMean(module: "KJVZip", for: EbSearch("God so loved")))
		let suggestion = library.suggestions(module: "KJVZip", for: EbSearch("lovedd")).first
		XCTAssertEqual(suggestion?.word, "lovedd")
		XCTAssertTrue(suggestion?.candidates.contains("loved") ?? false)

		let marks = library.searchMarks(forModule: "KJVZip", reference: "John 3", options: [.headings], search: EbSearch("Nicodemus Eden"))
		XCTAssertEqual(marks.count, 3)
		XCTAssertEqual(Set(marks.map(\.length)), ["Nicodemus".count])
		XCTAssertEqual(marks, library.searchMarks(forModule: "KJVZip", book: "John", chapter: 3, options: [.headings], search: EbSearch("Nicodemus")))
		XCTAssertEqual(library.searchMarks(forModule: "Nope", reference: "John 3", options: [], search: EbSearch("God")), [])
		library.deleteSearchIndex("KJVZip")
		XCTAssertFalse(library.hasSearchIndex("KJVZip"))
	}

	func testVersificationAndReferences() throws {
		let books = EbVersification.books("KJV")
		XCTAssertEqual(books.count, 66)
		XCTAssertEqual(books.first?.osis, "Gen")
		XCTAssertEqual(books.first?.chapters, 50)
		XCTAssertEqual(books.first { $0.osis == "3John" }?.name, "3 John")
		XCTAssertTrue(books.first { $0.osis == "Matt" }?.newTestament ?? false)
		XCTAssertTrue(EbVersification.systems.contains("NRSV"))
		XCTAssertEqual(EbVersification.verses(inReference: "III John 2").map(\.text), ["3 John 1:2"])
		XCTAssertEqual(EbVersification.verses(inReference: "Gen 4:25-26", versification: "KJV").map(\.text), ["Genesis 4:25", "Genesis 4:26"])
		XCTAssertEqual(EbVersification.locales.first?.name, "en")

		XCTAssertEqual(EbVersification.chooseLocale(preferredLanguages: ["de-AT", "en"]), "de")
		XCTAssertEqual(EbVersification.locale, "de")
		XCTAssertEqual(EbVersification.books("KJV").first?.name, "1. Mose")
		let john = EbVersification.verses(inReference: "Joh 3:16")
		XCTAssertEqual(john.map(\.text) + john.map(\.englishText), ["Johannes 3:16", "John 3:16"])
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
		files["https://example.org/Scriptures/translations.csv"] = Data("""
			translationId,downloadable,title,languageCode,languageName,languageNameInEnglish,Redistributable,UpdateDate,OTbooks,textDirection
			grcx,True,Greek,grc,Ἑλληνικά,Ancient Greek,True,2026-12-02,39,ltr
			deu2,True,Zweite,deu,Deutsch,"German, Standard",False,2026-12-01,0,ltr
			deu1,True,erste,deu,Deutsch,"German, Standard",True,2026-12-01,0,ltr
			zzz1,True,Other,xyzzy,Xyz,Xyzzyish,True,2026-12-01,0,rtl

			""".utf8)
		let folder = Self.fixtures.appendingPathComponent("modules/texts/kjvzip")
		var listing = "<html><body><pre>"
		for file in try FileManager.default.contentsOfDirectory(atPath: folder.path).sorted() {
			let body = try Data(contentsOf: folder.appendingPathComponent(file))
			files["https://example.org/sword/modules/texts/kjvzip/\(file)"] = body
			listing += "<a href=\"\(file)\">\(file)</a>  02-Dec-2026 10:00  \(body.count)\n"
		}
		files["https://example.org/sword/modules/texts/kjvzip/"] = Data((listing + "</pre></body></html>").utf8)
		files["https://example.org/master.conf"] = Data("[Repos]\n1=HTTPSPackagePreference=Found|found.example|/sword\n".utf8)
		Served.files = files
	}

	/// An app's configuration of sources: one of each format, and a list to find more in.
	private static let configuration = """
		{"version": 1, "sourceLists": [{"format": "sword-master-list", "url": "https://example.org/master.conf"}],
		 "sources": [{"id": "main", "caption": "Main", "format": "sword", "url": "https://example.org/main/"},
		             {"id": "test", "caption": "Bibles", "format": "usfm", "catalogue": "https://example.org/Scriptures/translations.csv",
		              "download": "https://example.org/Scriptures/{id}_usfm.zip"}]}
		"""

	func testTheLibrarysOwnSources() throws {
		let folder = root.appendingPathComponent("own-sources").path
		XCTAssertNil(EbInstallManager(directory: folder, configuration: "{"), "a configuration that cannot be read")
		let installer = try XCTUnwrap(EbInstallManager(directory: folder))
		let crosswire = try XCTUnwrap(installer.sources.first)
		XCTAssertEqual(crosswire.format, .sword)
		XCTAssertEqual(crosswire.indexURL?.absoluteString, "https://crosswire.org/ftpmirror/pub/sword/raw/mods.d.tar.gz")
		let ebible = try XCTUnwrap(installer.sources.first { $0.format == .usfm })
		XCTAssertEqual(ebible.downloadURL(id: "deu1")?.absoluteString, "https://ebible.org/Scriptures/deu1_usfm.zip")
		XCTAssertEqual(ebible.detailsURL(id: "deu1")?.absoluteString, "https://ebible.org/Scriptures/details.php?id=deu1")
		XCTAssertFalse(EbSource.sword(caption: "Old", url: "ftp://example.org/sword").usable)
	}

	func testDownloadsFromASource() throws {
		try serveSource()
		let configuration = URLSessionConfiguration.ephemeral
		configuration.protocolClasses = [Served.self]
		var statuses: [(UInt, UInt)] = []
		let installer = try XCTUnwrap(EbInstallManager(directory: root.appendingPathComponent("installer").path,
		                                               configuration: Self.configuration, fetcher: URLSessionFetcher(configuration: configuration),
		                                               status: { _, total, done in statuses.append((total, done)) }))
		XCTAssertEqual(installer.sources.map(\.caption), ["Main", "Bibles"], "the configuration's")
		let source = EbSource.sword(caption: "Test", url: "https://example.org/sword/")
		XCTAssertTrue(installer.add(source))
		XCTAssertFalse(installer.add(source))
		XCTAssertFalse(installer.add(.sword(caption: "Bare", url: "example.org")), "no scheme")
		XCTAssertEqual(installer.sources.last, EbSource.sword(id: "Test", caption: "Test", url: "https://example.org/sword/"))
		XCTAssertEqual(installer.refreshSources(), EbInstallManager.refused)

		XCTAssertEqual(installer.refresh(sourceCaption: "Test"), EbInstallManager.refused, "nothing fetched before the disclaimer")
		installer.confirmDisclaimer()
		XCTAssertEqual(installer.refreshSources(), 0)
		XCTAssertEqual(installer.sources.map(\.caption), ["Main", "Bibles", "Test", "Found"])
		XCTAssertEqual(installer.refresh(sourceCaption: "Test"), 0)
		XCTAssertEqual(statuses.last.map { $0.0 == $0.1 }, true)

		let empty = root.appendingPathComponent("empty")
		try FileManager.default.createDirectory(at: empty.appendingPathComponent("mods.d"), withIntermediateDirectories: true)
		let target = try XCTUnwrap(EbLibrary(path: empty.path, observesChanges: false))
		XCTAssertNil(installer.offered(sourceCaption: "Missing", comparedWith: target))
		let offered = try XCTUnwrap(installer.offered(sourceCaption: "Test", comparedWith: target, locale: Locale(identifier: "de")))
		XCTAssertEqual(offered.map(\.kind), [.bible, .dictionary])
		let english = try XCTUnwrap(offered.first?.languages.first)
		XCTAssertEqual([english.code, english.name, english.ownName], ["en", "Englisch", "English"])
		let kjv = try XCTUnwrap(english.works.first { $0.info.name == "KJVZip" })
		XCTAssertEqual(kjv.status, .new)
		XCTAssertEqual(kjv.info.kind, .bible)
		XCTAssertEqual(installer.offeredModule("KJVZip", sourceCaption: "Test", comparedWith: target), kjv)
		XCTAssertEqual(installer.offeredModule("KJVZip", sourceCaption: "Test", comparedWith: library)?.status, .same)
		XCTAssertNil(installer.offeredModule("Nope", sourceCaption: "Test", comparedWith: target))
		XCTAssertEqual(installer.offeredConfigEntry("SourceType", module: "KJVZip", sourceCaption: "Test"), "OSIS")
		XCTAssertNil(installer.offeredConfigEntry("NoSuchKey", module: "KJVZip", sourceCaption: "Test"))
		XCTAssertEqual(installer.offeredAbout(module: "KJVZip", sourceCaption: "Test").first?.text, "KJVZip")
		func status() -> EbOfferedModule.Status? {
			installer.offeredModule("KJVZip", sourceCaption: "Test", comparedWith: target)?.status
		}

		XCTAssertEqual(installer.install(module: "KJVZip", sourceCaption: "Test", into: target), 0)
		XCTAssertTrue(try XCTUnwrap(target.passage(forModule: "KJVZip", reference: "John 3:16")?.first).text.hasPrefix("For God so loved"))
		XCTAssertEqual(status(), .same)
		XCTAssertNotEqual(installer.install(module: "Nope", sourceCaption: "Test", into: target), 0)
		XCTAssertEqual(installer.uninstall(module: "KJVZip", from: target), 0)
		XCTAssertNil(target.info(forModule: "KJVZip"))

		XCTAssertTrue(installer.remove(caption: "Test"))
		XCTAssertFalse(installer.remove(caption: "Test"))
		XCTAssertEqual(installer.refresh(sourceCaption: "Missing"), -10, "SWORD's code for a source it does not have")

		// the USFM Bibles a source lists, by language in the reader's order
		let bibles = try XCTUnwrap(installer.sources.first { $0.format == .usfm })
		XCTAssertNil(bibles.detailsURL(id: "deu1"))
		let languages = try installer.usfmCatalogue(source: bibles, locale: Locale(identifier: "de"))
		XCTAssertEqual(languages.map(\.code), ["grc", "de", "xyzzy"])
		XCTAssertEqual(languages.map(\.name), ["Altgriechisch", "Deutsch", "Xyzzyish"])
		XCTAssertEqual(languages.map(\.ownName), ["Ἑλληνικά", "Deutsch", "Xyz"])
		XCTAssertEqual(languages[1].works.map(\.id), ["deu1", "deu2"])
		let record = languages[0].works[0]
		XCTAssertEqual([record.languageCode, record.updateDate, record.repositoryID], ["grc", "2026-12-02", "test"])
		XCTAssertEqual(record.oldTestamentBooks, 39)
		XCTAssertTrue(languages[2].works[0].rightToLeft)
		XCTAssertThrowsError(try installer.installUsfm(source: bibles, record: record, into: library), "its download is not there") {
			XCTAssertEqual(($0 as? EbError)?.httpStatus, 404)
		}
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
