// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
import XCTest
@testable import eBiblia

/// The text model in Swift: its reader against the library's own reading of every fixture text, and each rule called once
/// over C. The rules themselves are tested in Rust (crates/ebtext), over the fixtures and the corpus.
final class EbScriptureTextTests: XCTestCase {
	private static let repository = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
		.deletingLastPathComponent().deletingLastPathComponent()
	private static let fixtures = repository.appendingPathComponent("crates/ebsword/tests/fixtures")
	private var root: URL!
	private var library: EbLibrary!

	override func setUpWithError() throws {
		EbVersification.locale = nil
		root = FileManager.default.temporaryDirectory.appendingPathComponent("ebiblia-text-\(UUID().uuidString)")
		try FileManager.default.createDirectory(at: root.appendingPathComponent("library"), withIntermediateDirectories: true)
		for folder in ["mods.d", "modules"] {
			try FileManager.default.copyItem(at: Self.fixtures.appendingPathComponent(folder),
			                                 to: root.appendingPathComponent("library/\(folder)"))
		}
		library = try XCTUnwrap(EbLibrary(path: root.appendingPathComponent("library").path, usfmFolder: nil, indexFolder: nil,
		                                  observesChanges: false))
	}

	override func tearDownWithError() throws {
		library = nil
		try? FileManager.default.removeItem(at: root)
	}

	/// John 3 of the KJV fixture, with what it can show.
	private func john3(_ options: EbTextOptions = [.headings, .footnotes, .crossReferences, .redLetter]) throws -> EbScriptureText {
		try XCTUnwrap(library.text(forModule: "KJVZip", book: "John", chapter: 3, options: options))
	}

	/// The reader read `text` as the library reads it: its values written as JSON are the library's JSON of its bytes, and the
	/// same values encoded by the library are the same bytes.
	private func check(_ text: EbScriptureText, _ name: String) throws {
		let library = try JSONSerialization.jsonObject(with: text.json()) as? NSDictionary
		let read = try JSONSerialization.jsonObject(with: Data(EbEncodedText.json(text).utf8)) as? NSDictionary
		XCTAssertEqual(read, library, name)
		let made = EbScriptureText(text: text.text, spans: text.spans, verses: text.verses, notes: text.notes, words: text.words,
		                           identity: text.identity)
		XCTAssertEqual(try made.encoded(), try text.encoded(), name)
		XCTAssertEqual(try EbScriptureText(encoded: made.encoded()), text, name)
	}

	func testEveryFixtureTextReadsAsTheLibraryReadsIt() throws {
		var texts = 0
		var kinds = Set<String>()
		func take(_ text: EbScriptureText, _ name: String) throws {
			try check(text, name)
			texts += 1
			kinds.formUnion(text.spans.map(\.attribute.kindName))
		}
		let optionSets: [EbTextOptions] = [[], [.headings, .footnotes, .crossReferences, .redLetter],
		                                   [.headings, .strongs, .morphology, .versePerLine]]
		for book in EbVersification.books("KJV") {
			for chapter in 1...book.chapters {
				for options in optionSets {
					if let text = library.text(forModule: "KJVZip", book: book.osis, chapter: chapter, options: options) {
						try take(text, "\(book.osis) \(chapter) \(options.rawValue)")
					}
				}
			}
		}
		let verse = try XCTUnwrap(library.verseText(forModule: "KJVZip", book: "John", chapter: 3, verse: 16, options: []))
		try take(verse, "John 3:16")
		for key in library.dictionaryKeys("DictZip") {
			try take(try XCTUnwrap(library.entryText(forModule: "DictZip", key: key)), key)
		}
		let example = try Data(contentsOf: Self.repository.appendingPathComponent("crates/ebtext/tests/fixtures/provider_example.json"))
		try take(try EbScriptureText(json: example), "provider_example.json")
		XCTAssertGreaterThan(texts, 10)
		XCTAssertTrue(kinds.isSuperset(of: ["block", "verseNumber", "redLetter", "strongs", "morph", "word", "footnote", "link",
		                                    "divineName"]), "\(kinds.sorted())")
	}

	func testTheTextIsReadUnitForUnit() throws {
		// encoded text with only TEXT: a BOM, a lone surrogate, a character beyond the BMP
		func encoded(_ units: [UInt16]) -> Data {
			var bytes = Data()
			func u16(_ v: UInt16) { bytes.append(contentsOf: [UInt8(v & 0xFF), UInt8(v >> 8)]) }
			func u32(_ v: Int) { u16(UInt16(v & 0xFFFF)); u16(UInt16(v >> 16)) }
			bytes.append(contentsOf: Array("EBTX".utf8))
			u16(2); u16(0); u32(1); u32(0)
			u32(1); u32(32); u32(2 * units.count); u32(0)
			units.forEach(u16)
			return bytes
		}
		let text = try EbScriptureText(encoded: encoded([0xFEFF, 0x41, 0xD800, 0x42, 0xD83D, 0xDE00]))
		XCTAssertEqual(Array(text.text.utf16), [0xFEFF, 0x41, 0xFFFD, 0x42, 0xD83D, 0xDE00])
		XCTAssertEqual(text.text, "\u{FEFF}A\u{FFFD}B😀")
		XCTAssertEqual(text.substring(utf16Start: 4, length: 2), "😀")
		XCTAssertEqual(try EbScriptureText(encoded: encoded([])).text, "")
	}

	func testTheReaderRefusesWhatIsNotEncodedText() throws {
		XCTAssertThrowsError(try EbScriptureText(encoded: Data("not encoded text at all".utf8)))
		let bytes = try john3().encoded()
		XCTAssertThrowsError(try EbScriptureText(encoded: bytes.prefix(bytes.count / 2)))
		var later = bytes
		later[4] = 3
		XCTAssertThrowsError(try EbScriptureText(encoded: later))
	}

	func testTheTextsRules() throws {
		let text = try john3()
		// a tap on verse 16's number, and on nothing
		let sixteen = try XCTUnwrap(text.verseRange(containing: 16))
		let tap = try XCTUnwrap(text.tapTarget(atUTF16Offset: sixteen.start))
		XCTAssertEqual(tap.kind, .verse)
		XCTAssertEqual(tap.key, "16")
		XCTAssertEqual(tap.context.verse, 16)
		XCTAssertEqual(tap.context.passage, text.identity)
		XCTAssertNil(text.tapTarget(atUTF16Offset: -1))
		XCTAssertNil(text.tapTarget(atUTF16Offset: text.text.utf16.count + 10))
		// a word with its Strong's number and code
		let strongs = try john3([.strongs, .morphology])
		let word = try XCTUnwrap((0..<strongs.text.utf16.count).lazy.compactMap { strongs.tapTarget(atUTF16Offset: $0) }
			.first { $0.kind == .word })
		XCTAssertNotNil(word.lexicalData)
		XCTAssertNotNil(word.context.wordReference)

		// copying a verse, a range, and nothing
		let copied = try XCTUnwrap(text.copiedText(verse: 16))
		XCTAssertTrue(copied.text.hasPrefix("16 For God so loved the world"), copied.text)
		XCTAssertEqual(copied.verses, 16...16)
		XCTAssertTrue(copied.takesInVerseNumber)
		XCTAssertEqual(text.copiedText(utf16Start: sixteen.start, length: sixteen.length), copied)
		XCTAssertNil(text.copiedText(verse: 99))
		XCTAssertEqual(text.copiedText(utf16Start: 5, length: 0), EbCopiedText(text: "", verses: nil))
		XCTAssertEqual(text.copiedText(verse: 16) { "John 3:\($0.lowerBound)" }, "John 3:16\n" + copied.text)

		// highlights
		let painted = text.resolve([EbHighlight(.verse(16), style: .bookmark(colour: "#FFCC00")),
		                            EbHighlight(.range(start: 0, length: 4), style: .search),
		                            EbHighlight(.verse(99), style: .search)])
		XCTAssertEqual(painted.count, 2)
		XCTAssertEqual(painted[0].style, .bookmark(colour: "#FFCC00"))
		XCTAssertEqual(painted[0].start + painted[0].length, sixteen.start + sixteen.length)
		XCTAssertEqual(painted[1], EbResolvedHighlight(start: 0, length: 4, style: .search))

		// validation, JSON and a heading
		XCTAssertEqual(text.validationProblems(), [])
		XCTAssertEqual(try EbScriptureText(json: text.json()), text)
		XCTAssertThrowsError(try EbScriptureText(json: Data("{\"spans\": []}".utf8)))
		let headed = text.prependingHeading("Nicodemus")
		XCTAssertTrue(headed.text.hasPrefix("Nicodemus\n"))
		XCTAssertEqual(headed.spans.first, EbScriptureText.Span(start: 0, length: 9, attribute: .block(.s1)))
		XCTAssertEqual(headed.verseRange(containing: 16)?.start, sixteen.start + 10)
		XCTAssertEqual(text.prependingHeading("  "), text)
		// every role is one the library knows, by the same name
		for role in EbParagraphRole.allCases {
			XCTAssertEqual(text.prependingHeading("A", role: role).spans.first?.attribute, .block(role), role.rawValue)
		}
		XCTAssertEqual(EbParagraphRole.named("mt"), .mt1)
		XCTAssertNil(EbParagraphRole.named("zz"))

		// a detail pane's sections as one text
		let entry = try XCTUnwrap(library.entryText(forModule: "DictZip", key: try XCTUnwrap(library.dictionaryKeys("DictZip").first)))
		let combined = EbDetailContent(title: "Both", sections: [.init(title: "One", text: entry), .init(title: nil, text: text)]).combined
		XCTAssertTrue(combined.text.hasPrefix("One\n" + entry.text + "\n\n" + text.text.prefix(10)))
		XCTAssertEqual(combined.spans.first, EbScriptureText.Span(start: 0, length: 3, attribute: .bold))
		XCTAssertEqual(combined.verses, [])
		XCTAssertEqual(combined.notes.map(\.id), (0..<text.notes.count + entry.notes.count).map { "d\($0 + 1)" })
		XCTAssertEqual(EbDetailContent(title: "", sections: []).combined, EbScriptureText())
	}

	func testATextMadeHere() throws {
		// as an app makes a message or a list of links: encoded when a rule first needs it, again after a change
		var made = EbScriptureText(text: "See John 3:16.", spans: [.init(start: 4, length: 9, attribute: .link(target: "John.3.16"))])
		XCTAssertEqual(made.tapTarget(atUTF16Offset: 6)?.key, "John.3.16")
		XCTAssertEqual(made.validationProblems(), [])
		made.text += " And 1 John 4:8."
		made.spans.append(.init(start: 19, length: 10, attribute: .link(target: "1John.4.8")))
		XCTAssertEqual(made.tapTarget(atUTF16Offset: 20)?.key, "1John.4.8")
		XCTAssertEqual(try EbScriptureText(encoded: made.encoded()), made)
		// spans are put in order
		made.spans.append(.init(start: 0, length: 3, attribute: .bold))
		XCTAssertEqual(made.spans.first?.attribute, .bold)

		// a text the library's model cannot hold has nothing to tap or paint, and says why
		let broken = EbScriptureText(text: "abc", spans: [.init(start: -1, length: 2, attribute: .bold)])
		XCTAssertThrowsError(try broken.encoded())
		XCTAssertNil(broken.tapTarget(atUTF16Offset: 0))
		XCTAssertEqual(broken.resolve([EbHighlight(.range(start: 0, length: 1), style: .search)]), [])
		XCTAssertEqual(broken.validationProblems().count, 1)
		// one the model holds but whose ranges are wrong
		let wrong = EbScriptureText(text: "abc", spans: [.init(start: 1, length: 9, attribute: .footnote(id: "n9"))])
		XCTAssertEqual(wrong.validationProblems().count, 2)
	}

	func testTheStyleSheet() throws {
		let classic = EbStyleSheet.classic
		XCTAssertEqual(classic.block(for: .q2).firstLineIndent, 2)
		XCTAssertEqual(classic.lineHeight, 1.4)
		XCTAssertEqual(try JSONDecoder().decode(EbStyleSheet.self, from: JSONEncoder().encode(classic)), classic)
		let text = try XCTUnwrap(library.text(forModule: "KJVZip", book: "Gen", chapter: 1, options: [.headings]))
		let blocks = classic.resolveBlocks(in: text)
		XCTAssertFalse(blocks.isEmpty)
		for block in blocks {
			XCTAssertEqual(block.style, classic.block(for: block.role))
			if case .block(let role)? = text.spans.first(where: { $0.start == block.start })?.attribute { XCTAssertEqual(role, block.role) }
		}
		// a host's own sheet
		var mine = classic
		let role = blocks[0].role
		mine.blocks[role] = EbStyleSheet.Block(sizeScale: 2, bold: true, spaceBefore: 1)
		XCTAssertEqual(mine.resolveBlocks(in: text)[0].style.sizeScale, 2)
		XCTAssertEqual(mine.resolveBlocks(in: text)[0].spaceBefore, 1)
		// the classic blocks are not sent (the library's own are used): the same as when they are, here through a role the
		// chapter does not have
		let unused = try XCTUnwrap(EbParagraphRole.allCases.first { r in !blocks.contains { $0.role == r } })
		var sent = classic
		sent.blocks[unused] = EbStyleSheet.Block(sizeScale: 3)
		XCTAssertEqual(sent.resolveBlocks(in: text), blocks)
		var taller = classic
		taller.lineHeight = 2
		XCTAssertEqual(taller.resolveBlocks(in: text), blocks)
	}
}
