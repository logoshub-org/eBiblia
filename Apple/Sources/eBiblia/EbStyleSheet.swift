// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// How each part of a text looks, in neutral units (em, multiples, roles by name): plain values with no fonts, colours or
// platform types, which a host adjusts and the platform's styler realises. The classic sheet and the resolution of a text's
// paragraphs against a sheet are the library's (crates/ebtext/src/style.rs): the sheet crosses as JSON, once per text shown.

import Foundation

public struct EbStyleSheet: Equatable, Sendable, Codable {

	public enum Alignment: String, Sendable, Codable {
		case leading, center, trailing
	}

	/// A colour by purpose; the platform's theme chooses the colour (and its night-mode one).
	public enum ColorRole: String, Sendable, Codable {
		case text, marker, redLetter, link
	}

	/// How one paragraph role looks. Lengths are in em, so one sheet serves every font size.
	public struct Block: Equatable, Sendable, Codable {
		public var sizeScale: Double
		public var bold: Bool
		public var italic: Bool
		public var alignment: Alignment
		/// The first line's indent from the leading edge.
		public var firstLineIndent: Double
		/// The indent of wrapped lines from the leading edge.
		public var wrapIndent: Double
		/// Space above the paragraph, dropped when it directly follows a paragraph of the same role.
		public var spaceBefore: Double
		/// Space below the paragraph. Between two paragraphs the gap is the larger of the first's space below and the second's
		/// above, not their sum.
		public var spaceAfter: Double

		public init(sizeScale: Double = 1, bold: Bool = false, italic: Bool = false, alignment: Alignment = .leading,
		            firstLineIndent: Double = 0, wrapIndent: Double = 0, spaceBefore: Double = 0, spaceAfter: Double = 0) {
			self.sizeScale = sizeScale
			self.bold = bold
			self.italic = italic
			self.alignment = alignment
			self.firstLineIndent = firstLineIndent
			self.wrapIndent = wrapIndent
			self.spaceBefore = spaceBefore
			self.spaceAfter = spaceAfter
		}

		private enum CodingKeys: String, CodingKey {
			case sizeScale, bold, italic, alignment, firstLineIndent, wrapIndent, spaceBefore, spaceAfter
		}

		/// `spaceAfter` may be left out (a sheet saved before it was): 0.
		public init(from decoder: Decoder) throws {
			let c = try decoder.container(keyedBy: CodingKeys.self)
			self.init(sizeScale: try c.decode(Double.self, forKey: .sizeScale), bold: try c.decode(Bool.self, forKey: .bold),
			          italic: try c.decode(Bool.self, forKey: .italic), alignment: try c.decode(Alignment.self, forKey: .alignment),
			          firstLineIndent: try c.decode(Double.self, forKey: .firstLineIndent),
			          wrapIndent: try c.decode(Double.self, forKey: .wrapIndent),
			          spaceBefore: try c.decode(Double.self, forKey: .spaceBefore),
			          spaceAfter: try c.decodeIfPresent(Double.self, forKey: .spaceAfter) ?? 0)
		}
	}

	/// A raised, smaller run: verse numbers, Strong's and morphology markers, footnote markers.
	public struct Superscript: Equatable, Sendable, Codable {
		public var sizeScale: Double
		/// The raise of its baseline, in em.
		public var raise: Double
		public var italic: Bool
		public var color: ColorRole

		public init(sizeScale: Double, raise: Double, italic: Bool, color: ColorRole) {
			self.sizeScale = sizeScale
			self.raise = raise
			self.italic = italic
			self.color = color
		}
	}

	/// Each role's rules; a role not here is a plain `Block()`.
	public var blocks: [EbParagraphRole: Block]
	/// The line's height, as a multiple of the font's size.
	public var lineHeight: Double
	public var verseNumber: Superscript
	/// Strong's and morphology markers.
	public var lexicalMarker: Superscript
	public var footnoteMarker: Superscript
	/// The size of `small` text, as a multiple of the body's.
	public var smallScale: Double
	/// The divine name is set as a full-size first letter and smaller capitals (LORD): the size of the smaller letters.
	public var divineNameScale: Double
	/// Raised text in the text itself (`superscript`); its colour is the text's own.
	public var superscript: Superscript
	/// The size of a ruby gloss, as a multiple of its base's.
	public var rubyScale: Double

	public init(blocks: [EbParagraphRole: Block], lineHeight: Double, verseNumber: Superscript, lexicalMarker: Superscript,
	            footnoteMarker: Superscript, smallScale: Double, divineNameScale: Double = 0.85,
	            superscript: Superscript = EbStyleSheet.defaultSuperscript, rubyScale: Double = 0.5) {
		self.blocks = blocks
		self.lineHeight = lineHeight
		self.verseNumber = verseNumber
		self.lexicalMarker = lexicalMarker
		self.footnoteMarker = footnoteMarker
		self.smallScale = smallScale
		self.divineNameScale = divineNameScale
		self.superscript = superscript
		self.rubyScale = rubyScale
	}

	/// Raised text's look when a sheet gives none: a verse number's size and raise.
	public static let defaultSuperscript = Superscript(sizeScale: 0.7, raise: 0.33, italic: false, color: .text)

	/// PocketSword's look, the library's classic sheet (`eb_style_sheet_classic`).
	public static let classic: EbStyleSheet = {
		do {
			return try JSONDecoder().decode(EbStyleSheet.self, from: EbCall.json { eb_style_sheet_classic($0) })
		} catch {
			fatalError("the library's classic style sheet does not read: \(error)")
		}
	}()

	/// A role's rules.
	public func block(for role: EbParagraphRole) -> Block {
		blocks[role] ?? Block()
	}

	/// The text's paragraphs with this sheet's rules, in order. Two paragraphs one directly after the other have one gap, the
	/// larger of the first's space below and the second's above, carried below the first; none when they have the same role.
	public func resolveBlocks(in text: EbScriptureText) -> [EbResolvedBlock] {
		guard let bytes = try? text.encoded() else { return [] }
		// Nothing when the blocks are the classic sheet's: the library then uses its own, with no JSON made or read (the
		// resolution reads only the blocks).
		let json: String?
		if blocks == EbStyleSheet.classic.blocks {
			json = nil
		} else {
			guard let sheet = try? JSONEncoder().encode(self) else { return [] }
			json = String(decoding: sheet, as: UTF8.self)
		}
		guard let table = try? bytes.withUnsafeBytes({ raw in
			try EbCall.table { out in
				let base = raw.bindMemory(to: UInt8.self).baseAddress
				guard let json else { return eb_text_blocks(base, raw.count, nil, out) }
				return json.withCString { eb_text_blocks(base, raw.count, $0, out) }
			}
		}) else { return [] }
		// a double is two cells, its bits, the low 32 first
		func double(_ row: Int, _ column: Int32) -> Double {
			Double(bitPattern: UInt64(table.cell(row, column)) | UInt64(table.cell(row, column + 1)) << 32)
		}
		// the role's rules are this sheet's: the library resolved with it, or with the classic sheet, whose blocks it has
		return (0..<table.rows).compactMap { row in
			EbParagraphRole.named(table.string(row, EB_BLOCK_ROLE)).map { role in
				EbResolvedBlock(start: table.cell(row, EB_BLOCK_START), length: table.cell(row, EB_BLOCK_LENGTH), role: role,
				                style: block(for: role), spaceBefore: double(row, EB_BLOCK_SPACE_BEFORE),
				                spaceAfter: double(row, EB_BLOCK_SPACE_AFTER))
			}
		}
	}

	// MARK: JSON: roles keyed by their names

	private enum CodingKeys: String, CodingKey {
		case blocks, lineHeight, verseNumber, lexicalMarker, footnoteMarker, smallScale, divineNameScale, superscript, rubyScale
	}

	/// A role's name not known is ignored, so a newer sheet loads; a sheet saved before ScriptureViewer 0.5.0 names `mt`, `ms`
	/// and `io` (a numbered name, when both are there, wins).
	public init(from decoder: Decoder) throws {
		let c = try decoder.container(keyedBy: CodingKeys.self)
		var blocks: [EbParagraphRole: Block] = [:]
		for (key, value) in try c.decode([String: Block].self, forKey: .blocks) {
			guard let role = EbParagraphRole.named(key) else { continue }
			if role.rawValue == key || blocks[role] == nil { blocks[role] = value }
		}
		self.init(blocks: blocks, lineHeight: try c.decode(Double.self, forKey: .lineHeight),
		          verseNumber: try c.decode(Superscript.self, forKey: .verseNumber),
		          lexicalMarker: try c.decode(Superscript.self, forKey: .lexicalMarker),
		          footnoteMarker: try c.decode(Superscript.self, forKey: .footnoteMarker),
		          smallScale: try c.decode(Double.self, forKey: .smallScale),
		          divineNameScale: try c.decodeIfPresent(Double.self, forKey: .divineNameScale) ?? 0.85,
		          superscript: try c.decodeIfPresent(Superscript.self, forKey: .superscript) ?? EbStyleSheet.defaultSuperscript,
		          rubyScale: try c.decodeIfPresent(Double.self, forKey: .rubyScale) ?? 0.5)
	}

	public func encode(to encoder: Encoder) throws {
		var c = encoder.container(keyedBy: CodingKeys.self)
		try c.encode(Dictionary(uniqueKeysWithValues: blocks.map { ($0.key.rawValue, $0.value) }), forKey: .blocks)
		try c.encode(lineHeight, forKey: .lineHeight)
		try c.encode(verseNumber, forKey: .verseNumber)
		try c.encode(lexicalMarker, forKey: .lexicalMarker)
		try c.encode(footnoteMarker, forKey: .footnoteMarker)
		try c.encode(smallScale, forKey: .smallScale)
		try c.encode(divineNameScale, forKey: .divineNameScale)
		try c.encode(superscript, forKey: .superscript)
		try c.encode(rubyScale, forKey: .rubyScale)
	}
}

/// One paragraph of a text with a sheet's rules applied: what a styler needs to make a paragraph style, nothing left to decide.
public struct EbResolvedBlock: Equatable, Sendable, Codable {
	public var start: Int
	public var length: Int
	public var role: EbParagraphRole
	public var style: EbStyleSheet.Block
	/// The space above, after the rules for paragraphs that follow one another.
	public var spaceBefore: Double
	/// The space below, after the same rules.
	public var spaceAfter: Double

	public init(start: Int, length: Int, role: EbParagraphRole, style: EbStyleSheet.Block, spaceBefore: Double,
	            spaceAfter: Double = 0) {
		self.start = start
		self.length = length
		self.role = role
		self.style = style
		self.spaceBefore = spaceBefore
		self.spaceAfter = spaceAfter
	}
}
