// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// What a search asks for and what it finds (`EbLibrary.search(module:for:in:)`).

import Foundation

/// A search: what the reader typed, and how they chose to have it taken. What is typed may say more than the choices do: `"a
/// phrase"`, `bless*` for a word's beginning, `AND` or `&&`, `OR` or `||`, parentheses, `lemma:G26` for a Strong's number.
public struct EbSearch: Hashable, Codable, Sendable {
	/// How the words typed side by side are taken.
	public enum Words: String, Codable, Sendable, CaseIterable {
		/// A verse has all of them.
		case all
		/// A verse has any of them.
		case any
		/// All that is typed is one phrase.
		case phrase
	}

	public var text: String
	public var words: Words
	/// Each word is a word's beginning ("bless" finds "blessed"); not a phrase's.
	public var wordStarts: Bool
	/// A word that is a Strong's number ("G26", "H0430" or "H430", "430" in either language) is that number; other words are
	/// words. Numbers are not a phrase: `.phrase` is then `.all`.
	public var strongs: Bool

	public init(_ text: String, words: Words = .all, wordStarts: Bool = false, strongs: Bool = false) {
		self.text = text
		self.words = words
		self.wordStarts = wordStarts
		self.strongs = strongs
	}

	/// The choices as the C interface takes them (`EB_SEARCH_*`).
	var how: UInt32 {
		var how: Int32 = 0
		switch words {
		case .all: break
		case .any: how |= EB_SEARCH_ANY_WORD
		case .phrase: how |= EB_SEARCH_PHRASE
		}
		if wordStarts { how |= EB_SEARCH_WORD_STARTS }
		if strongs { how |= EB_SEARCH_STRONGS }
		return UInt32(how)
	}
}

/// Where a search looks.
public enum EbSearchRange: Hashable, Sendable {
	case all, oldTestament, newTestament
	/// The book of a reference ("John 3" searches John), in `EbVersification.locale` or in English.
	case book(String)
}

/// A verse a search found.
public struct EbSearchHit: Hashable, Sendable {
	/// The book's OSIS id ("John").
	public var book: String
	public var chapter: Int
	/// For a title, the verse it stands before.
	public var verse: Int
	/// The last verse of a bridge, or nil.
	public var lastVerse: Int?
	/// Found in a psalm's canonical title, not in the verse.
	public var title: Bool
	/// The reference in `EbVersification.locale` ("John 3:16", "3 John 1:2"); a bridge's whole ("John 3:16-17").
	public var text: String
	/// The reference in English.
	public var englishText: String
}

/// A range of a text (`ScriptureText.text`), in UTF-16.
public struct EbTextRange: Hashable, Sendable {
	public var start: Int
	public var length: Int

	public init(start: Int, length: Int) {
		self.start = start
		self.length = length
	}
}

/// "Did you mean …?": a word of a search the index lacks, and its closest words.
public struct EbSuggestion: Hashable, Decodable, Sendable {
	public var word: String
	public var candidates: [String]
}
