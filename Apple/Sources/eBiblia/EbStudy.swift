// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The study resolver: what a tap leads to (a lexicon's entry, a note's words, a reference's verses, a dictionary's entry, a
// link to open), found by the library in the installed modules and Bibles (`eb_library_study`).

import Foundation

/// What the app gives the resolver with a tap. All of it may be left as it is.
public struct EbStudySettings: Equatable, Sendable, Encodable {
	/// The Bible the reader has open: references are read in it.
	public var bible: String?
	/// The locale references are named in ("de"); nil: English.
	public var locale: String?
	/// The lexicons the reader chose, best first; the usual ones follow, then every other of the kind.
	public var lexicons: EbStudyLexicons
	/// Whether a Strong's number's entry ends with a link that searches the Bible for it ("search://H7225").
	public var searchLink: Bool
	/// Whether a reference is a link to open the Bible there (a reading plan's) rather than its verses.
	public var opensBible: Bool
	/// The app's own words for the resolver's messages.
	public var words: EbStudyWords

	public init(bible: String? = nil, locale: String? = nil, lexicons: EbStudyLexicons = EbStudyLexicons(), searchLink: Bool = true,
	            opensBible: Bool = false, words: EbStudyWords = EbStudyWords()) {
		self.bible = bible
		self.locale = locale
		self.lexicons = lexicons
		self.searchLink = searchLink
		self.opensBible = opensBible
		self.words = words
	}

	func json() -> String? {
		(try? JSONEncoder().encode(self)).map { String(decoding: $0, as: UTF8.self) }
	}
}

/// The lexicons the reader chose for each kind, best first.
public struct EbStudyLexicons: Equatable, Sendable, Encodable {
	public var strongsGreek: [String]
	public var strongsHebrew: [String]
	public var morphologyGreek: [String]
	public var morphologyHebrew: [String]

	public init(strongsGreek: [String] = [], strongsHebrew: [String] = [], morphologyGreek: [String] = [], morphologyHebrew: [String] = []) {
		self.strongsGreek = strongsGreek
		self.strongsHebrew = strongsHebrew
		self.morphologyGreek = morphologyGreek
		self.morphologyHebrew = morphologyHebrew
	}
}

/// The resolver's words in the app's language; each left nil is in English. In `notIn`, "{entry}" and "{lexicons}" stand for
/// the entry and the modules looked in; in `notInstalled`, "{module}" for the module.
public struct EbStudyWords: Equatable, Sendable, Encodable {
	/// "Find all occurrences": the search link under a Strong's entry.
	public var findAllOccurrences: String?
	public var noGreekStrongsLexicon: String?
	public var noHebrewStrongsLexicon: String?
	public var noGreekMorphologyLexicon: String?
	public var noHebrewMorphologyLexicon: String?
	/// For a code no kind of module explains (Strong's tense numbers).
	public var morphologyNotExplained: String?
	/// "{entry} is not in {lexicons}."
	public var notIn: String?
	/// "{module} is not installed."
	public var notInstalled: String?
	public var noCommentary: String?

	public init(findAllOccurrences: String? = nil, noGreekStrongsLexicon: String? = nil, noHebrewStrongsLexicon: String? = nil,
	            noGreekMorphologyLexicon: String? = nil, noHebrewMorphologyLexicon: String? = nil,
	            morphologyNotExplained: String? = nil, notIn: String? = nil, notInstalled: String? = nil, noCommentary: String? = nil) {
		self.findAllOccurrences = findAllOccurrences
		self.noGreekStrongsLexicon = noGreekStrongsLexicon
		self.noHebrewStrongsLexicon = noHebrewStrongsLexicon
		self.noGreekMorphologyLexicon = noGreekMorphologyLexicon
		self.noHebrewMorphologyLexicon = noHebrewMorphologyLexicon
		self.morphologyNotExplained = morphologyNotExplained
		self.notIn = notIn
		self.notInstalled = notInstalled
		self.noCommentary = noCommentary
	}
}

/// What a tap leads to: a text to show under its title, or a link to open ("bible:///John%203:16", "search://H7225", a web
/// address).
public struct EbStudyAnswer: Equatable {
	public var title: String
	/// What to show; its spans' links are taps of kind `link`, answered as any other tap.
	public var text: EbScriptureText?
	public var link: String?

	public init(title: String, text: EbScriptureText?, link: String?) {
		self.title = title
		self.text = text
		self.link = link
	}

	/// The answer in the call's JSON; nil for null.
	init?(json: Data) throws {
		guard let object = try JSONSerialization.jsonObject(with: json, options: [.fragmentsAllowed]) as? [String: Any] else { return nil }
		var text: EbScriptureText?
		if let words = object["text"] as? [String: Any] {
			text = try EbScriptureText(json: JSONSerialization.data(withJSONObject: words))
		}
		self.init(title: object["title"] as? String ?? "", text: text, link: object["link"] as? String)
	}
}

extension EbLibrary {

	/// What a tap leads to (a target `tapTarget(atUTF16Offset:)` gave, or one made by hand: only its kind and key are needed):
	/// a Strong's number or a morphology code, the first lexicon that has it, or why none does; a word, each of its numbers and
	/// codes in one text; a note, its words and the verses its references name; a cross-reference or a reference, its verses
	/// (at most 40) each a link to it; a dictionary's link, its entry; a web, search or bible link, itself to open. Nil when it
	/// leads nowhere (a verse number, a passage with no verses).
	public func study(_ target: EbTapTarget, settings: EbStudySettings = EbStudySettings()) -> EbStudyAnswer? {
		guard let target = try? JSONEncoder().encode(target) else { return nil }
		let json = String(decoding: target, as: UTF8.self)
		return (try? EbCall.json { eb_library_study(handle, json, settings.json(), $0) }).flatMap { try? EbStudyAnswer(json: $0) }
	}

	/// What a commentary says on one verse (`book` an OSIS id), titled by the module and the verse ("MHC John 3:16"), or the
	/// settings' `noCommentary` words when it says nothing there. Nil when there is no such module or book.
	public func studyCommentary(forModule name: String, book: String, chapter: Int, verse: Int,
	                            settings: EbStudySettings = EbStudySettings()) -> EbStudyAnswer? {
		(try? EbCall.json {
			eb_library_study_commentary(handle, name, book, Int32(clamping: chapter), Int32(clamping: verse), settings.json(), $0)
		}).flatMap { try? EbStudyAnswer(json: $0) }
	}
}
