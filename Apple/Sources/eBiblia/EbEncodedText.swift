// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Encoded text, version 2, read into the model: the bytes the library writes of a text (crates/ebtext/src/encoded.rs, and
// docs/ARCHITECTURE.md §5, which set out the layout), read field for field. A text made in Swift is encoded by the library,
// from its JSON.
//
// Little-endian; every section starts at a multiple of 8.
// - Header (16 bytes): "EBTX", the version (u16), flags (u16), the number of sections (u32), 0 (u32); then per section its
//   id, offset and length (three u32). A section not known is skipped; one not there is empty.
// - TEXT (1): UTF-16LE. SPANS (2): the count, then columns start, length, value (u32) and kind (u16). VERSES (3): five u32
//   each (verse, start, length, a bridge's last verse or 0, label). NOTES (4): five u32 each (id, text, kind, the first of
//   its references in REFS and their count). WORDS (5): four u32 each. STRINGS (6): the count, count + 1 offsets, UTF-8.
//   LEX (7): four counts, then Strong's numbers (three u32), codes (four u32), words' data (six u32) and the list. REFS (8):
//   string indexes. IDENTITY (9): work, versification, book, chapter. NONE is 0xFFFFFFFF.

import Foundation

/// Why bytes are not encoded text this reader can read.
public struct EbEncodedTextError: Error, Equatable, CustomStringConvertible {
	public var description: String

	public init(_ description: String) {
		self.description = description
	}
}

/// A text's parts, as encoded text gives them.
struct EbEncodedText {
	/// The version this reader reads.
	static let version = 2
	static let none = 0xFFFF_FFFF

	var text = ""
	var spans: [EbScriptureText.Span] = []
	var verses: [EbScriptureText.VerseRange] = []
	var notes: [EbScriptureText.Note] = []
	var words: [EbScriptureText.WordAnchor] = []
	var identity: EbPassageIdentity?

	/// The bytes, read in place.
	private struct Bytes {
		let base: UnsafeRawBufferPointer

		var count: Int { base.count }

		func check(_ at: Int, _ length: Int) throws {
			if at < 0 || length < 0 || at > count - length { throw EbEncodedTextError("encoded text: a value past the end") }
		}

		func u16(_ at: Int) throws -> Int {
			try check(at, 2)
			return Int(UInt16(littleEndian: base.loadUnaligned(fromByteOffset: at, as: UInt16.self)))
		}

		func u32(_ at: Int) throws -> Int {
			try check(at, 4)
			return Int(UInt32(littleEndian: base.loadUnaligned(fromByteOffset: at, as: UInt32.self)))
		}

		func utf16(_ at: Int, _ length: Int) throws -> String {
			try check(at, length)
			if length % 2 != 0 { throw EbEncodedTextError("encoded text: the text is not UTF-16") }
			if length == 0 { return "" }
			// An NSString keeps the UTF-16 as it is, as UIKit and AppKit want it; a Swift string would be made UTF-8 (a long
			// chapter took 0.67 ms that way on the simulator, against 1 µs). Read the same: a BOM kept, a lone surrogate U+FFFD.
			guard let start = base.baseAddress,
			      let string = NSString(bytes: start + at, length: length, encoding: String.Encoding.utf16LittleEndian.rawValue)
			else { throw EbEncodedTextError("encoded text: the text is not UTF-16") }
			return string as String
		}

		func utf8(_ at: Int, _ length: Int) throws -> String {
			try check(at, length)
			return String(decoding: UnsafeRawBufferPointer(rebasing: base[at..<(at + length)]), as: UTF8.self)
		}
	}

	private static func corrupt(_ what: String) -> EbEncodedTextError { EbEncodedTextError("encoded text: " + what) }

	static func read(_ data: Data) throws -> EbEncodedText {
		try data.withUnsafeBytes { try read(Bytes(base: $0)) }
	}

	private static func read(_ b: Bytes) throws -> EbEncodedText {
		if b.count < 16 || !b.base.starts(with: [0x45, 0x42, 0x54, 0x58]) { throw EbEncodedTextError("not encoded text") }   // "EBTX"
		let readVersion = try b.u16(4)
		if readVersion != version { throw EbEncodedTextError("encoded text version \(readVersion), not \(version)") }
		let sectionCount = try b.u32(8)
		if sectionCount > (b.count - 16) / 12 { throw corrupt("too many sections") }

		var starts = [Int](repeating: -1, count: 10)
		var lengths = [Int](repeating: 0, count: 10)
		for i in 0..<sectionCount {
			let at = 16 + 12 * i
			let id = try b.u32(at), offset = try b.u32(at + 4), length = try b.u32(at + 8)
			if offset + length > b.count { throw corrupt("a section past the end") }
			if id >= 1 && id < starts.count {
				starts[id] = offset
				lengths[id] = length
			}
		}

		// STRINGS
		var strings: [String] = []
		if starts[6] >= 0 {
			let at = starts[6]
			let n = try b.u32(at)
			if n > lengths[6] / 4 { throw corrupt("too many strings") }
			let blob = at + 4 + 4 * (n + 1)
			strings.reserveCapacity(n)
			for k in 0..<n {
				let from = try b.u32(at + 4 + 4 * k), to = try b.u32(at + 8 + 4 * k)
				if to < from || blob + to > at + lengths[6] { throw corrupt("a string past its section") }
				strings.append(try b.utf8(blob + from, to - from))
			}
		}
		func string(_ index: Int) throws -> String {
			if index >= strings.count { throw corrupt("a string that is not there") }
			return strings[index]
		}
		func optionalString(_ index: Int) throws -> String? { index == none ? nil : try string(index) }

		// LEX
		var numbers: [EbStrongsNumber] = []
		var codes: [EbMorphologyCode] = []
		var data: [EbLexicalData] = []
		if starts[7] >= 0 {
			let lex = starts[7]
			let numberCount = try b.u32(lex), codeCount = try b.u32(lex + 4)
			let dataCount = try b.u32(lex + 8), listCount = try b.u32(lex + 12)
			if 16 + 4 * (3 * numberCount + 4 * codeCount + 6 * dataCount + listCount) > lengths[7] { throw corrupt("LEX past its section") }
			var at = lex + 16
			for _ in 0..<numberCount {
				let language = try b.u32(at)
				numbers.append(EbStrongsNumber(language: language == 1 ? .greek : language == 2 ? .hebrew : nil,
				                               number: try b.u32(at + 4), suffix: try optionalString(try b.u32(at + 8))))
				at += 12
			}
			for _ in 0..<codeCount {
				let scheme: EbMorphologyCode.Scheme
				switch try b.u32(at) {
				case 1: scheme = .robinson
				case 2: scheme = .oshm
				case 3: scheme = .packard
				case 4: scheme = .strongsMorph
				case 5: scheme = .unfoldingWord
				default: scheme = .other(try optionalString(try b.u32(at + 4)) ?? "")
				}
				codes.append(EbMorphologyCode(scheme: scheme, code: try string(try b.u32(at + 8)),
				                              language: try optionalString(try b.u32(at + 12))))
				at += 16
			}
			let list = at + 24 * dataCount
			func items(_ row: Int, _ column: Int) throws -> [Int] {
				let first = try b.u32(row + column), count = try b.u32(row + column + 4)
				if first + count > listCount { throw corrupt("a word's data past the list") }
				return try (0..<count).map { try b.u32(list + 4 * (first + $0)) }
			}
			for k in 0..<dataCount {
				let row = at + 24 * k
				let strongs = try items(row, 0).map { index -> EbStrongsNumber in
					if index >= numbers.count { throw corrupt("a Strong's number that is not there") }
					return numbers[index]
				}
				let morphology = try items(row, 8).map { index -> EbMorphologyCode in
					if index >= codes.count { throw corrupt("a morphology code that is not there") }
					return codes[index]
				}
				data.append(EbLexicalData(strongs: strongs, morphology: morphology, unrecognised: try items(row, 16).map(string)))
			}
		}

		// REFS
		var references: [String] = []
		if starts[8] >= 0 {
			let n = try b.u32(starts[8])
			if 4 + 4 * n > lengths[8] { throw corrupt("REFS past its section") }
			references = try (0..<n).map { try string(try b.u32(starts[8] + 4 + 4 * $0)) }
		}

		var result = EbEncodedText()
		if starts[1] >= 0 { result.text = try b.utf16(starts[1], lengths[1]) }

		// SPANS
		if starts[2] >= 0 {
			let at = starts[2]
			let n = try b.u32(at)
			if 4 + 14 * n > lengths[2] { throw corrupt("SPANS past its section") }
			result.spans.reserveCapacity(n)
			for k in 0..<n {
				let value = try b.u32(at + 4 + 4 * (2 * n + k))
				let attribute: EbScriptureText.Attribute?
				switch try b.u16(at + 4 + 12 * n + 2 * k) {
				case 1: attribute = EbParagraphRole(rawValue: try string(value)).map { .block($0) }   // a role not known: a paragraph
				case 2: attribute = .verseNumber(value)
				case 3: attribute = .redLetter
				case 4: attribute = .small
				case 5: attribute = .bold
				case 6: attribute = .italic
				case 7:
					if value >= numbers.count { throw corrupt("a Strong's number that is not there") }
					attribute = .strongs(numbers[value])
				case 8:
					if value >= codes.count { throw corrupt("a morphology code that is not there") }
					attribute = .morph(codes[value])
				case 9:
					if value >= data.count { throw corrupt("a word's data that is not there") }
					attribute = .word(data[value])
				case 10: attribute = .footnote(id: try string(value))
				case 11: attribute = .link(target: try string(value))
				case 12: attribute = .divineName
				case 13: attribute = .superscript
				case 14: attribute = .ruby(gloss: try string(value))
				default: attribute = nil   // a kind not known: its text shows plain
				}
				if let attribute {
					result.spans.append(EbScriptureText.Span(start: try b.u32(at + 4 + 4 * k), length: try b.u32(at + 4 + 4 * (n + k)),
					                                         attribute: attribute))
				}
			}
		}

		// VERSES
		if starts[3] >= 0 {
			let n = try b.u32(starts[3])
			if 4 + 20 * n > lengths[3] { throw corrupt("VERSES past its section") }
			result.verses = try (0..<n).map { k in
				let at = starts[3] + 4 + 20 * k
				let last = try b.u32(at + 12)
				return EbScriptureText.VerseRange(verse: try b.u32(at), start: try b.u32(at + 4), length: try b.u32(at + 8),
				                                  lastVerse: last == 0 ? nil : last, label: try optionalString(try b.u32(at + 16)))
			}
		}

		// NOTES
		if starts[4] >= 0 {
			let n = try b.u32(starts[4])
			if 4 + 20 * n > lengths[4] { throw corrupt("NOTES past its section") }
			result.notes = try (0..<n).map { k in
				let at = starts[4] + 4 + 20 * k
				let first = try b.u32(at + 12), count = try b.u32(at + 16)
				if first + count > references.count { throw corrupt("a note's references past REFS") }
				return EbScriptureText.Note(id: try string(try b.u32(at)), text: try string(try b.u32(at + 4)),
				                            references: Array(references[first..<(first + count)]),
				                            kind: try b.u32(at + 8) == 1 ? .crossReference : .footnote)
			}
		}

		// WORDS
		if starts[5] >= 0 {
			let n = try b.u32(starts[5])
			if 4 + 16 * n > lengths[5] { throw corrupt("WORDS past its section") }
			result.words = try (0..<n).map { k in
				let at = starts[5] + 4 + 16 * k
				return EbScriptureText.WordAnchor(verse: try b.u32(at), index: try b.u32(at + 4), start: try b.u32(at + 8),
				                                  length: try b.u32(at + 12))
			}
		}

		// IDENTITY
		if starts[9] >= 0 {
			let at = starts[9]
			if lengths[9] < 16 { throw corrupt("IDENTITY past its section") }
			let chapter = try b.u32(at + 12)
			result.identity = EbPassageIdentity(work: try string(try b.u32(at)), versification: try string(try b.u32(at + 4)),
			                                    book: try string(try b.u32(at + 8)), chapter: chapter == none ? nil : chapter)
		}
		return result
	}

	/// A text's encoded bytes, made by the library from its JSON. Throws `EbError` for a text its model cannot hold.
	static func encode(_ text: EbScriptureText) throws -> Data {
		let json = try json(text)
		return try EbCall.json { eb_text_from_json(json, $0) }
	}

	/// The text in the JSON form the library reads (`eb_text_from_json`).
	static func json(_ text: EbScriptureText) throws -> String {
		let encoder = JSONEncoder()
		func value<T: Encodable>(_ item: T) throws -> Any { try JSONSerialization.jsonObject(with: encoder.encode(item)) }
		var spans: [[String: Any]] = []
		for span in text.spans {
			var o: [String: Any] = ["start": span.start, "length": span.length, "kind": span.attribute.kindName]
			switch span.attribute {
			case .block(let role): o["role"] = role.rawValue
			case .verseNumber(let verse): o["verse"] = verse
			case .strongs(let number): o["number"] = try value(number)
			case .morph(let code): o["code"] = try value(code)
			case .word(let data): o["lexical"] = try value(data)
			case .footnote(let id): o["id"] = id
			case .link(let target): o["target"] = target
			case .ruby(let gloss): o["gloss"] = gloss
			case .redLetter, .small, .bold, .italic, .divineName, .superscript: break
			}
			spans.append(o)
		}
		var object: [String: Any] = [
			"text": text.text,
			"spans": spans,
			"verses": text.verses.map { v -> [String: Any] in
				var o: [String: Any] = ["verse": v.verse, "start": v.start, "length": v.length]
				o["lastVerse"] = v.lastVerse
				o["label"] = v.label
				return o
			},
			"notes": text.notes.map { ["id": $0.id, "text": $0.text, "references": $0.references, "kind": $0.kind.rawValue] },
			"words": text.words.map { ["verse": $0.verse, "index": $0.index, "start": $0.start, "length": $0.length] },
		]
		if let identity = text.identity { object["identity"] = try value(identity) }
		return String(decoding: try JSONSerialization.data(withJSONObject: object), as: UTF8.self)
	}
}
