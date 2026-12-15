// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The text's rules: where a tap lands, what a copy gives, where highlights paint, what is wrong with a text, the text as JSON
// and back, a heading put above it, a detail pane's sections made one text. Each is a call of the library over the text's
// encoded bytes (`eb_text_*`), which keeps nothing between calls; the rules are the library's (crates/ebtext), tested there.
// A text the library's model cannot hold (a negative offset, length or number) has nothing to tap, copy or paint.

import Foundation

extension EbScriptureText {

	/// A rule's JSON, called over the text's bytes.
	private func rule(_ body: (UnsafePointer<UInt8>, Int, UnsafeMutablePointer<eb_buffer>) -> Int32) throws -> Data {
		let bytes = try encoded()
		return try bytes.withUnsafeBytes { raw in
			let base = raw.bindMemory(to: UInt8.self).baseAddress!   // encoded text is never empty
			return try EbCall.json { body(base, raw.count, $0) }
		}
	}

	private func rule<T: Decodable>(_ type: T.Type, _ body: (UnsafePointer<UInt8>, Int, UnsafeMutablePointer<eb_buffer>) -> Int32) -> T? {
		guard let json = try? rule(body) else { return nil }
		return try? JSONDecoder().decode(T.self, from: json)
	}

	// MARK: Taps

	/// What a tap at a UTF-16 offset lands on: the most specific of what lies there (a marker over a link, a link over a
	/// verse number, a verse number over a word); nil when nothing there can be tapped.
	public func tapTarget(atUTF16Offset offset: Int) -> EbTapTarget? {
		guard offset >= 0, offset <= Int(UInt32.max) else { return nil }
		return rule(EbTapTarget?.self) { eb_text_tap($0, $1, UInt32(offset), $2) } ?? nil
	}

	// MARK: Copying

	/// A UTF-16 range as copied: the words, without notes' letters, markers or word joiners, verse numbers plain and set apart
	/// by a space, the spaces in each line collapsed and empty lines at either end left out. The range is clipped to the text.
	public func copiedText(utf16Start start: Int, length: Int) -> EbCopiedText {
		rule(EbCopiedText.self) { eb_text_copied($0, $1, Int64(start), Int64(length), $2) } ?? EbCopiedText(text: "", verses: nil)
	}

	/// One verse as copied (a bridge's whole, or a verse in parts from its first part to the end of its last); nil when the
	/// text has no such verse.
	public func copiedText(verse: Int) -> EbCopiedText? {
		guard verse >= 0, verse <= Int(UInt32.max) else { return nil }
		return rule(EbCopiedText?.self) { eb_text_copied_verse($0, $1, UInt32(verse), $2) } ?? nil
	}

	/// One verse as copied, with a line above it naming the verses it holds (`referenceLine` makes it; nil or empty for
	/// none); nil when the text has no such verse.
	public func copiedText(verse: Int, referenceLine: (ClosedRange<Int>) -> String?) -> String? {
		guard let copied = copiedText(verse: verse) else { return nil }
		guard let range = copied.verses, let line = referenceLine(range), !line.isEmpty else { return copied.text }
		return line + "\n" + copied.text
	}

	// MARK: Highlights

	/// Where highlights paint, in their order. A verse is painted from its number to its end (a bridge's whole, a verse in
	/// parts every part); a verse the text does not hold, and a range not wholly inside the text or empty, paint nothing.
	public func resolve(_ highlights: [EbHighlight]) -> [EbResolvedHighlight] {
		let given: [[String: Any]] = highlights.map { highlight in
			let colour: Any = highlight.style.colour ?? NSNull()
			var o: [String: Any] = ["style": ["name": highlight.style.name, "colour": colour] as [String: Any]]
			switch highlight.target {
			case .verse(let verse): o["verse"] = verse
			case .range(let start, let length):
				o["start"] = start
				o["length"] = length
			}
			return o
		}
		guard let data = try? JSONSerialization.data(withJSONObject: given) else { return [] }
		let json = String(decoding: data, as: UTF8.self)
		return rule([EbResolvedHighlight].self) { eb_text_highlights($0, $1, json, $2) } ?? []
	}

	// MARK: Validation

	/// What in the text breaks the model's rules, a line each (the first 100 at most), for a provider to check what it
	/// makes; empty when it keeps them all.
	public func validationProblems() -> [String] {
		do {
			_ = try encoded()
		} catch {
			return ["the text cannot be held: \(error)"]
		}
		return rule([String].self) { eb_text_problems($0, $1, $2) } ?? []
	}

	// MARK: JSON

	/// A text from JSON (another provider's text, for the same viewer): `{"text", "spans", "verses", "notes", "words",
	/// "identity"}`, as `ebiblia.h` sets out under `eb_text_json`. Only `text` is required; a span of a kind not known, or a
	/// block of a role not known, is left out. Throws `EbError` for JSON that is not a text.
	public init(json: Data) throws {
		let text = String(decoding: json, as: UTF8.self)
		try self.init(encoded: EbCall.json { eb_text_from_json(text, $0) })
	}

	/// The text as JSON, in the form `init(json:)` reads.
	public func json() throws -> Data {
		try rule { eb_text_json($0, $1, $2) }
	}

	// MARK: Headings

	/// The text with `heading` on a line of its own above it, in `role`: a dictionary's entry under its word. Everything that
	/// points into the text moves down; a heading blank once trimmed changes nothing.
	public func prependingHeading(_ heading: String, role: EbParagraphRole = .s1) -> EbScriptureText {
		guard let data = try? rule({ eb_text_prepending_heading($0, $1, heading, role.rawValue, $2) }),
		      let text = try? EbScriptureText(encoded: data) else { return self }
		return text
	}
}

/// What a tap is on. A host may add its own.
public struct EbTapKind: RawRepresentable, Hashable, Sendable, Codable, ExpressibleByStringLiteral {
	public var rawValue: String
	public init(rawValue: String) { self.rawValue = rawValue }
	public init(stringLiteral value: String) { self.rawValue = value }

	/// A Strong's number marker: the key is its display ("H7225").
	public static let strongs = EbTapKind(rawValue: "strongs")
	/// A morphology marker: the key is its token ("robinson:N-NSF").
	public static let morph = EbTapKind(rawValue: "morph")
	/// A footnote's marker: the key is its id; the note's "text" and "references" are in the attributes.
	public static let footnote = EbTapKind(rawValue: "footnote")
	/// A cross-reference's marker, as `footnote`.
	public static let crossReference = EbTapKind(rawValue: "crossReference")
	/// A link to a passage: the key is the reference.
	public static let scripture = EbTapKind(rawValue: "scripture")
	/// A link to an entry of another work: "work" and "entry" in the attributes.
	public static let entry = EbTapKind(rawValue: "entry")
	/// A verse number: the key is the verse.
	public static let verse = EbTapKind(rawValue: "verse")
	/// A word with lexical data of its own (`EbTapTarget.lexicalData`; as text, "lemma" and "morph" in the attributes).
	public static let word = EbTapKind(rawValue: "word")
	/// Any other link: the key is the target as written.
	public static let link = EbTapKind(rawValue: "link")
}

/// Where in the text a tap fell.
public struct EbTapContext: Equatable, Sendable, Codable {
	/// The UTF-16 offset tapped.
	public var offset: Int
	/// The verse the offset lies in, when the text has verses.
	public var verse: Int?
	/// The word (its index in the verse) the offset lies in, when the text has words.
	public var wordIndex: Int?
	/// The chapter the text is, when it says.
	public var passage: EbPassageIdentity?

	public init(offset: Int, verse: Int? = nil, wordIndex: Int? = nil, passage: EbPassageIdentity? = nil) {
		self.offset = offset
		self.verse = verse
		self.wordIndex = wordIndex
		self.passage = passage
	}

	/// The durable name of the word tapped.
	public var wordReference: EbWordReference? {
		guard let passage, let verse, let wordIndex else { return nil }
		return EbWordReference(passage: passage, verse: verse, index: wordIndex)
	}
}

/// What a tap landed on.
public struct EbTapTarget: Equatable, Sendable, Codable {
	public var kind: EbTapKind
	public var key: String
	/// Everything else the text said: a link's "work" and "entry", a note's "text" and "references"; a Strong's number's
	/// "language" ("Greek", "Hebrew"), a code's "scheme", "code" and "language", a word's "lemma" and "morph".
	public var attributes: [String: String]
	public var context: EbTapContext
	/// The number of a `strongs` target.
	public var strongs: EbStrongsNumber?
	/// The code of a `morph` target.
	public var morphology: EbMorphologyCode?
	/// The data of a `word` target.
	public var lexicalData: EbLexicalData?

	public init(kind: EbTapKind, key: String, attributes: [String: String] = [:], context: EbTapContext,
	            strongs: EbStrongsNumber? = nil, morphology: EbMorphologyCode? = nil, lexicalData: EbLexicalData? = nil) {
		self.kind = kind
		self.key = key
		self.attributes = attributes
		self.context = context
		self.strongs = strongs
		self.morphology = morphology
		self.lexicalData = lexicalData
	}
}

/// Text as copied.
public struct EbCopiedText: Equatable, Sendable, Decodable {
	public var text: String
	/// The verses it touches, the first to the last; nil for a text with none.
	public var verses: ClosedRange<Int>?
	/// Whether it takes in a verse number, so that the copy starts at a verse rather than inside one.
	public var takesInVerseNumber: Bool

	public init(text: String, verses: ClosedRange<Int>?, takesInVerseNumber: Bool = false) {
		self.text = text
		self.verses = verses
		self.takesInVerseNumber = takesInVerseNumber
	}

	private struct Verses: Decodable {
		var first: Int
		var last: Int
	}

	private enum CodingKeys: String, CodingKey { case text, verses, takesInVerseNumber }

	public init(from decoder: Decoder) throws {
		let c = try decoder.container(keyedBy: CodingKeys.self)
		let verses = try c.decodeIfPresent(Verses.self, forKey: .verses)
		self.init(text: try c.decode(String.self, forKey: .text), verses: verses.map { $0.first...max($0.first, $0.last) },
		          takesInVerseNumber: try c.decode(Bool.self, forKey: .takesInVerseNumber))
	}
}

/// How a highlight looks, by purpose: the theme chooses the colour, or a bookmark's own `colour` ("#RRGGBB").
public struct EbHighlightStyle: Hashable, Sendable, Codable {
	/// "search", "bookmark", or a host's own.
	public var name: String
	public var colour: String?

	public init(name: String, colour: String? = nil) {
		self.name = name
		self.colour = colour
	}

	/// A search's hits.
	public static let search = EbHighlightStyle(name: "search")
	/// A bookmark's verses, in its colour.
	public static func bookmark(colour: String?) -> EbHighlightStyle { EbHighlightStyle(name: "bookmark", colour: colour) }
}

/// Something to highlight: a whole verse, or a UTF-16 range.
public struct EbHighlight: Equatable, Sendable {
	public enum Target: Equatable, Sendable {
		case verse(Int)
		case range(start: Int, length: Int)
	}

	public var target: Target
	public var style: EbHighlightStyle

	public init(_ target: Target, style: EbHighlightStyle) {
		self.target = target
		self.style = style
	}
}

/// A highlight resolved to the range it paints.
public struct EbResolvedHighlight: Equatable, Sendable, Codable {
	public var start: Int
	public var length: Int
	public var style: EbHighlightStyle

	public init(start: Int, length: Int, style: EbHighlightStyle) {
		self.start = start
		self.length = length
		self.style = style
	}
}

/// Something to show beside the text: one or more sections, each a text.
public struct EbDetailContent: Equatable, Sendable {
	public struct Section: Equatable, Sendable {
		public var title: String?
		public var text: EbScriptureText

		public init(title: String? = nil, text: EbScriptureText) {
			self.title = title
			self.text = text
		}
	}

	public var title: String
	public var sections: [Section]

	public init(title: String, sections: [Section]) {
		self.title = title
		self.sections = sections
	}

	public init(title: String, text: EbScriptureText) {
		self.init(title: title, sections: [Section(text: text)])
	}

	/// The sections as one text, for a view that shows one: each title that is not empty a bold line above its text, a blank
	/// line between sections. Notes are named "d1", "d2" …; verses and words are left out, as the pane follows no verse. A
	/// section the library's model cannot hold is left out.
	public var combined: EbScriptureText {
		let parts = sections.compactMap { section in (try? section.text.encoded()).map { (section.title, $0) } }
		let copies = parts.map { part -> UnsafeMutableRawBufferPointer in
			let copy = UnsafeMutableRawBufferPointer.allocate(byteCount: part.1.count, alignment: 8)
			part.1.copyBytes(to: copy)
			return copy
		}
		let titles = parts.map { $0.0.flatMap { strdup($0) } }
		defer {
			copies.forEach { $0.deallocate() }
			titles.forEach { free($0) }
		}
		let texts: [UnsafePointer<UInt8>?] = copies.map { UnsafePointer($0.baseAddress?.assumingMemoryBound(to: UInt8.self)) }
		let titlePointers: [UnsafePointer<CChar>?] = titles.map { $0.map { UnsafePointer($0) } }
		let lengths = parts.map { $0.1.count }
		guard let data = try? EbCall.json({ eb_text_combined(titlePointers, texts, lengths, parts.count, $0) }),
		      let text = try? EbScriptureText(encoded: data) else { return EbScriptureText() }
		return text
	}
}
