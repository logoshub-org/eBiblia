// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The text the reader shows: a chapter, a dictionary's entry, what a commentary says on a verse, as plain values. One string
// and labelled ranges of it: spans carry meaning, never fonts or colours, and the platform's styler resolves them. Every
// offset counts UTF-16 code units, which match NSString's and Kotlin's String's indexing.
//
// Order: `spans` are in start order (the longer first where two start together, else as given), `verses` and `words` in start
// order. The library's texts come in that order; a text made here is put in it.
//
// The text's rules (`EbTextRules.swift`) are calls over its encoded bytes, which a text from the library keeps; a text made
// or changed here is encoded when a rule first needs it.

import Foundation

public struct EbScriptureText: Equatable, Sendable {
	/// The whole chapter or entry as plain text; "\n" separates paragraphs.
	public var text: String { didSet { carrier = EbTextCarrier() } }
	/// Half-open UTF-16 ranges carrying meaning, in start order (the longer first where two start together). Assigning puts
	/// them in that order.
	public var spans: [Span] {
		didSet {
			spans = Self.ordered(spans)
			carrier = EbTextCarrier()
		}
	}
	/// Verse number to range, for scrolling to a verse and following the reader's place. A verse's range starts at its number
	/// and runs to the next verse's (trailing white space left out). Empty for a text without verses (a dictionary's entry).
	public var verses: [VerseRange] { didSet { carrier = EbTextCarrier() } }
	/// The notes the `footnote` spans name; their text is not part of `text`, the span marks where the note's marker is.
	public var notes: [Note] { didSet { carrier = EbTextCarrier() } }
	/// Every word of Bible text, in order. Saved highlights, notes and selections name a word by its verse and index, which
	/// do not move when the options do; offsets do.
	public var words: [WordAnchor] { didSet { carrier = EbTextCarrier() } }
	/// Which chapter this is, when the library said; needed to name a word durably (`reference(for:)`).
	public var identity: EbPassageIdentity? { didSet { carrier = EbTextCarrier() } }

	/// The encoded bytes, kept for the rules; not part of the value.
	var carrier: EbTextCarrier

	public init(text: String = "", spans: [Span] = [], verses: [VerseRange] = [], notes: [Note] = [], words: [WordAnchor] = [],
	            identity: EbPassageIdentity? = nil) {
		self.text = text
		self.spans = Self.ordered(spans)
		self.verses = Self.inStartOrder(verses) { $0.start }
		self.notes = notes
		self.words = Self.inStartOrder(words) { $0.start }
		self.identity = identity
		self.carrier = EbTextCarrier()
	}

	/// A text from its encoded bytes, as the library gives them (`encoded()`). Throws `EbEncodedTextError` for bytes that
	/// are not encoded text, of another version, or cut short.
	public init(encoded data: Data) throws {
		let parts = try EbEncodedText.read(data)
		self.init(text: parts.text, spans: parts.spans, verses: parts.verses, notes: parts.notes, words: parts.words,
		          identity: parts.identity)
		carrier = EbTextCarrier(data)
	}

	/// The text's encoded bytes, which `init(encoded:)` reads. Throws `EbError` for a text the library's model cannot hold:
	/// a negative offset, length or number.
	public func encoded() throws -> Data {
		try carrier.bytes { try EbEncodedText.encode(self) }
	}

	public static func == (a: EbScriptureText, b: EbScriptureText) -> Bool {
		a.text == b.text && a.spans == b.spans && a.verses == b.verses && a.notes == b.notes && a.words == b.words
			&& a.identity == b.identity
	}

	/// One span: in JSON flat, its start, length and kind, and the one value that kind carries.
	public struct Span: Equatable, Sendable {
		public var start: Int
		public var length: Int
		public var attribute: Attribute

		public init(start: Int, length: Int, attribute: Attribute) {
			self.start = start
			self.length = length
			self.attribute = attribute
		}
	}

	public enum Attribute: Equatable, Sendable {
		/// A heading, poetry line, list item or other paragraph with a role. An ordinary paragraph has no span; "\n" alone
		/// separates it.
		case block(EbParagraphRole)
		case verseNumber(Int)
		case redLetter
		case small
		case bold
		case italic
		/// A marker showing a Strong's number ("<07225>"), with the number it shows.
		case strongs(EbStrongsNumber)
		/// A marker showing a morphology code ("(N-NSF)"), with the code it shows.
		case morph(EbMorphologyCode)
		/// A word carrying its lexical data; its text is styled as usual, and this makes it tappable.
		case word(EbLexicalData)
		case footnote(id: String)
		case link(target: String)
		/// The divine name, conventionally in small capitals.
		case divineName
		/// Raised text: an ordinal's ending, a footnote's number in the text.
		case superscript
		/// Base text with a gloss set over it: how to read the base, as a Chinese character's pinyin.
		case ruby(gloss: String)

		/// The kind's name in the text's JSON ("verseNumber").
		public var kindName: String {
			switch self {
			case .block: return "block"
			case .verseNumber: return "verseNumber"
			case .redLetter: return "redLetter"
			case .small: return "small"
			case .bold: return "bold"
			case .italic: return "italic"
			case .strongs: return "strongs"
			case .morph: return "morph"
			case .word: return "word"
			case .footnote: return "footnote"
			case .link: return "link"
			case .divineName: return "divineName"
			case .superscript: return "superscript"
			case .ruby: return "ruby"
			}
		}
	}

	/// One verse of the text, or a bridge of several (USFM `\v 1-2`). `verse` is the first in either case, so words,
	/// references, scrolling and highlights key on it.
	public struct VerseRange: Equatable, Sendable {
		public var verse: Int
		public var start: Int
		public var length: Int
		/// The last verse of a bridge (2 for `1-2`); nil for a single verse.
		public var lastVerse: Int?
		/// The number as printed where it is not just the verse or the bridge: a published number (USFM `\vp`), or a part
		/// such as "3a". Nil to print the number.
		public var label: String?

		public init(verse: Int, start: Int, length: Int, lastVerse: Int? = nil, label: String? = nil) {
			self.verse = verse
			self.start = start
			self.length = length
			self.lastVerse = lastVerse.flatMap { $0 > verse ? $0 : nil }
			self.label = label
		}

		/// The last verse the range holds: `lastVerse` for a bridge, otherwise `verse`.
		public var endVerse: Int { lastVerse ?? verse }

		/// Whether the range holds this verse (any verse of a bridge).
		public func contains(verse number: Int) -> Bool { number >= verse && number <= endVerse }

		/// The number to show: the label, the bridge ("1-2") or the verse.
		public var displayNumber: String { label ?? (lastVerse.map { "\(verse)-\($0)" } ?? String(verse)) }
	}

	public struct Note: Equatable, Sendable {
		public enum Kind: String, Equatable, Sendable {
			case footnote, crossReference
		}

		public var id: String
		/// The note's text, its white space collapsed.
		public var text: String
		/// The OSIS references it cites ("Exod.25.5").
		public var references: [String]
		public var kind: Kind

		public init(id: String, text: String, references: [String] = [], kind: Kind = .footnote) {
			self.id = id
			self.text = text
			self.references = references
			self.kind = kind
		}
	}

	/// One word of Bible text: its verse, its place in the verse (from 0) and its UTF-16 range, without the punctuation
	/// around it.
	public struct WordAnchor: Equatable, Sendable {
		public var verse: Int
		public var index: Int
		public var start: Int
		public var length: Int

		public init(verse: Int, index: Int, start: Int, length: Int) {
			self.verse = verse
			self.index = index
			self.start = start
			self.length = length
		}
	}

	/// The text of a UTF-16 range, such as a verse's; nil for a range not inside the text.
	public func substring(utf16Start start: Int, length: Int) -> String? {
		let u = text.utf16
		guard start >= 0, length >= 0, start + length <= u.count else { return nil }
		let from = u.index(u.startIndex, offsetBy: start)
		let to = u.index(from, offsetBy: length)
		return String(u[from..<to])
	}

	/// The verse range that holds this verse: the verse, the bridge it is part of, or its first part when it comes in parts
	/// (USFM `\v 14a` … `\v 14b`).
	public func verseRange(containing verse: Int) -> VerseRange? {
		verses.first { $0.contains(verse: verse) }
	}

	/// The durable name of one of the text's words; nil when the text has no identity.
	public func reference(for anchor: WordAnchor) -> EbWordReference? {
		identity.map { EbWordReference(passage: $0, verse: anchor.verse, index: anchor.index) }
	}

	/// The word a saved name points to in this text; nil when it names another passage (work, versification, book or
	/// chapter) or a word not shown under the present options.
	public func anchor(for reference: EbWordReference) -> WordAnchor? {
		guard reference.passage == identity else { return nil }
		return words.first { $0.verse == reference.verse && $0.index == reference.index }
	}

	/// The spans in the model's order: by start, the longer first where two start together, else as given.
	static func ordered(_ spans: [Span]) -> [Span] {
		var inOrder = true
		var index = 1
		while index < spans.count && inOrder {
			let before = spans[index - 1], span = spans[index]
			inOrder = !(span.start < before.start || (span.start == before.start && span.length > before.length))
			index += 1
		}
		if inOrder { return spans }
		return spans.enumerated().sorted { a, b in
			if a.element.start != b.element.start { return a.element.start < b.element.start }
			if a.element.length != b.element.length { return a.element.length > b.element.length }
			return a.offset < b.offset
		}.map(\.element)
	}

	/// Items in start order, the order given where two start together.
	/// `start` is a function, not a key path: a key path is read through the runtime, which made this check of a chapter's
	/// words take about 60 times as long.
	static func inStartOrder<T>(_ items: [T], start: (T) -> Int) -> [T] {
		var index = 1
		while index < items.count {
			if start(items[index]) < start(items[index - 1]) {
				return items.enumerated().sorted { a, b in
					let x = start(a.element), y = start(b.element)
					return x != y ? x < y : a.offset < b.offset
				}.map(\.element)
			}
			index += 1
		}
		return items
	}
}

/// A text's encoded bytes, made once when first needed and shared by its copies until one of them changes.
final class EbTextCarrier: @unchecked Sendable {
	private let lock = NSLock()
	private var encoded: Data?

	init(_ encoded: Data? = nil) {
		self.encoded = encoded
	}

	func bytes(_ make: () throws -> Data) throws -> Data {
		lock.lock()
		defer { lock.unlock() }
		if let encoded { return encoded }
		let made = try make()
		encoded = made
		return made
	}
}

/// The chapter a text is.
public struct EbPassageIdentity: Hashable, Sendable, Codable {
	/// The work, "KJV".
	public var work: String
	/// The versification its verse numbers follow ("KJV", "LXX"): the same chapter holds other verses under another, so saved
	/// data carries it.
	public var versification: String
	/// The OSIS book, "Gen".
	public var book: String
	/// The chapter; nil for what is not a chapter (an introduction).
	public var chapter: Int?

	public init(work: String, versification: String, book: String, chapter: Int?) {
		self.work = work
		self.versification = versification
		self.book = book
		self.chapter = chapter
	}
}

/// A durable name for one word, which saved highlights, notes and selections use: it does not depend on the options, the
/// font or offsets.
public struct EbWordReference: Hashable, Sendable, Codable {
	public var passage: EbPassageIdentity
	public var verse: Int
	/// The word's place in the verse, from 0.
	public var index: Int

	public init(passage: EbPassageIdentity, verse: Int, index: Int) {
		self.passage = passage
		self.verse = verse
		self.index = index
	}

	/// The verse as an OSIS reference, "Gen.1.1"; nil without a chapter.
	public var osisVerse: String? { passage.chapter.map { "\(passage.book).\($0).\(verse)" } }
}

/// A Strong's number: G3056, H7225, H1234a. In JSON `{"language": "hebrew", "number": 7225, "suffix": "a"}`, the language and
/// the suffix left out when there are none.
public struct EbStrongsNumber: Hashable, Sendable, Codable {
	public enum Language: String, Hashable, Sendable, Codable {
		case greek, hebrew
	}

	/// Nil when the source gives bare digits, which may be either language.
	public var language: Language?
	/// 7225: leading zeros are not part of it.
	public var number: Int
	/// The letter some lexicons add for a sense of the number ("a" in H1234a).
	public var suffix: String?

	public init(language: Language?, number: Int, suffix: String? = nil) {
		self.language = language
		self.number = number
		self.suffix = (suffix?.isEmpty ?? true) ? nil : suffix
	}

	/// "H7225", "G3056", "3056" (no language), "H1234a": for showing.
	public var display: String {
		(language.map { $0 == .hebrew ? "H" : "G" } ?? "") + String(number) + (suffix ?? "")
	}

	/// "strong:H7225", as OSIS writes it (without leading zeros): what `EbLibrary.lexicon(for:preferring:)` takes.
	public var token: String { "strong:" + display }
}

/// A morphology code and its scheme. In JSON `{"scheme": "robinson", "code": "N-NSF", "language": "He"}`.
public struct EbMorphologyCode: Hashable, Sendable, Codable {
	public enum Scheme: Hashable, Sendable {
		/// Robinson's Greek codes (`robinson:N-NSF`).
		case robinson
		/// The Open Scriptures Hebrew morphology (`oshm:HVqp3ms`).
		case oshm
		/// Packard's Greek codes.
		case packard
		/// Strong's tense numbers (`strongMorph:TH8799`): the code is the number, the language its letter.
		case strongsMorph
		/// unfoldingWord's codes, as eBible.org's USFM writes them with no scheme (`He,Ncmsa`).
		case unfoldingWord
		/// Any other scheme, by its name as written; "" when the source names none.
		case other(String)

		/// The name the sources write before the colon ("robinson", "strongMorph"); "unfoldingWord" for unfoldingWord's.
		public var name: String {
			switch self {
			case .robinson: return "robinson"
			case .oshm: return "oshm"
			case .packard: return "packard"
			case .strongsMorph: return "strongMorph"
			case .unfoldingWord: return "unfoldingWord"
			case .other(let name): return name
			}
		}

		/// The scheme a name stands for, ignoring case.
		public init(name: String) {
			switch name.lowercased() {
			case "robinson": self = .robinson
			case "oshm": self = .oshm
			case "packard": self = .packard
			case "strongmorph": self = .strongsMorph
			case "unfoldingword": self = .unfoldingWord
			default: self = .other(name)
			}
		}
	}

	public var scheme: Scheme
	/// "N-NSF", "HVqp3ms", "8799", "Ncmsa".
	public var code: String
	/// The language where the code names it, as the source writes it: "He" in `He,Ncmsa`, "H" in `TH8799`.
	public var language: String?

	public init(scheme: Scheme, code: String, language: String? = nil) {
		self.scheme = scheme
		self.code = code
		self.language = (language?.isEmpty ?? true) ? nil : language
	}

	/// The code as the sources write it: "robinson:N-NSF", "strongMorph:TH8799", "He,Ncmsa", or the bare code for no scheme:
	/// what `EbLibrary.lexicon(for:preferring:)` takes.
	public var token: String {
		switch scheme {
		case .strongsMorph: return language.map { "strongMorph:T" + $0 + code } ?? "strongMorph:" + code
		case .unfoldingWord: return language.map { $0 + "," + code } ?? code
		case .other(let name): return name.isEmpty ? code : name + ":" + code
		default: return scheme.name + ":" + code
		}
	}

	private enum CodingKeys: String, CodingKey { case scheme, code, language }

	public init(from decoder: Decoder) throws {
		let c = try decoder.container(keyedBy: CodingKeys.self)
		self.init(scheme: Scheme(name: try c.decodeIfPresent(String.self, forKey: .scheme) ?? ""),
		          code: try c.decode(String.self, forKey: .code), language: try c.decodeIfPresent(String.self, forKey: .language))
	}

	public func encode(to encoder: Encoder) throws {
		var c = encoder.container(keyedBy: CodingKeys.self)
		try c.encode(scheme.name, forKey: .scheme)
		try c.encode(code, forKey: .code)
		try c.encodeIfPresent(language, forKey: .language)
	}
}

/// What a word carries: its Strong's numbers and morphology codes, and the lemma tokens neither covers, kept as they came
/// (`lemma.TR:και`). In JSON `{"strongs": [...], "morphology": [...], "unrecognised": [...]}`, each left out when empty.
public struct EbLexicalData: Hashable, Sendable, Codable {
	public var strongs: [EbStrongsNumber]
	public var morphology: [EbMorphologyCode]
	public var unrecognised: [String]

	public init(strongs: [EbStrongsNumber] = [], morphology: [EbMorphologyCode] = [], unrecognised: [String] = []) {
		self.strongs = strongs
		self.morphology = morphology
		self.unrecognised = unrecognised
	}

	public var isEmpty: Bool { strongs.isEmpty && morphology.isEmpty && unrecognised.isEmpty }

	/// The lemma tokens, Strong's numbers first: "strong:H7225 lemma.TR:και"; nil when there are none.
	public var lemmaText: String? {
		let tokens = strongs.map(\.token) + unrecognised
		return tokens.isEmpty ? nil : tokens.joined(separator: " ")
	}

	/// The morphology tokens: "robinson:N-NSF"; nil when there are none.
	public var morphText: String? {
		morphology.isEmpty ? nil : morphology.map(\.token).joined(separator: " ")
	}

	private enum CodingKeys: String, CodingKey { case strongs, morphology, unrecognised }

	public init(from decoder: Decoder) throws {
		let c = try decoder.container(keyedBy: CodingKeys.self)
		self.init(strongs: try c.decodeIfPresent([EbStrongsNumber].self, forKey: .strongs) ?? [],
		          morphology: try c.decodeIfPresent([EbMorphologyCode].self, forKey: .morphology) ?? [],
		          unrecognised: try c.decodeIfPresent([String].self, forKey: .unrecognised) ?? [])
	}

	public func encode(to encoder: Encoder) throws {
		var c = encoder.container(keyedBy: CodingKeys.self)
		if !strongs.isEmpty { try c.encode(strongs, forKey: .strongs) }
		if !morphology.isEmpty { try c.encode(morphology, forKey: .morphology) }
		if !unrecognised.isEmpty { try c.encode(unrecognised, forKey: .unrecognised) }
	}
}
