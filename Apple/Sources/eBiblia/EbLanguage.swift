// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Languages by their codes, and the groups the download lists are in. The same calls as Kotlin's EbLanguage.

import Foundation

/// The languages of modules and Bibles, by their codes.
public enum EbLanguage {

	/// The code in eBiblia's one spelling, the same for a SWORD module's and a USFM Bible's: "de" for "deu" or "ger", "sr-Latn"
	/// for "srp_latn". A code of no language known is given back as it is.
	public static func code(_ code: String) -> String { known(code).code }

	/// The language's name for the reader: the system's in `locale` ("Deutsch" for a German reader), or eBiblia's English one for
	/// a language the system does not know; the code when neither knows it.
	public static func name(_ code: String, in locale: Locale = .current) -> String {
		let known = known(code)
		return systemName(known.code, in: locale) ?? known.name ?? known.code
	}

	/// The language's name in itself ("Deutsch", "Ελληνικά"), as the system has it; nil when it does not.
	public static func ownName(_ code: String) -> String? {
		let code = known(code).code
		return systemName(code, in: Locale(identifier: code))
	}

	private struct Known: Decodable {
		var code: String
		var name: String?
	}

	private static func known(_ code: String) -> Known {
		(try? EbCall.decode(Known.self) { eb_language(code, $0) }) ?? Known(code: code, name: nil)
	}

	/// The system's name for a code; nil when it does not know the language (it then gives the code, or nothing).
	static func systemName(_ code: String, in locale: Locale) -> String? {
		guard let language = code.split(separator: "-").first.map(String.init),
		      let named = locale.localizedString(forLanguageCode: language), !named.isEmpty,
		      named.caseInsensitiveCompare(language) != .orderedSame else { return nil }
		return locale.localizedString(forIdentifier: code) ?? named
	}
}

/// What there is in one language.
public struct EbLanguageGroup<Work> {
	/// As `EbLanguage.code` writes it ("de").
	public var code: String
	/// For the reader, as `EbLanguage.name`; for a language the system does not know, what the list itself calls it.
	public var name: String
	/// In the language itself ("Deutsch"), nil when nothing says.
	public var ownName: String?
	public var works: [Work]
}

extension EbLanguageGroup: Equatable where Work: Equatable {}

/// The groups as the library gives them, the works under their own key.
struct EbLanguageList<Work: Decodable>: Decodable {
	private struct Key: CodingKey {
		var stringValue: String
		var intValue: Int? { nil }
		init(stringValue: String) { self.stringValue = stringValue }
		init?(intValue: Int) { nil }
	}

	var code: String
	var name: String
	var ownName: String?
	var works: [Work]

	init(from decoder: Decoder) throws {
		let values = try decoder.container(keyedBy: Key.self)
		code = try values.decode(String.self, forKey: Key(stringValue: "code"))
		name = try values.decode(String.self, forKey: Key(stringValue: "name"))
		ownName = try values.decodeIfPresent(String.self, forKey: Key(stringValue: "ownName"))
		let key = values.contains(Key(stringValue: "modules")) ? "modules" : "bibles"
		works = try values.decode([Work].self, forKey: Key(stringValue: key))
	}

	/// The groups named for the reader of `locale`, in the order of those names there.
	static func groups(_ lists: [Self], in locale: Locale) -> [EbLanguageGroup<Work>] {
		lists.map {
			EbLanguageGroup(code: $0.code, name: EbLanguage.systemName($0.code, in: locale) ?? $0.name,
			                ownName: $0.ownName ?? EbLanguage.ownName($0.code), works: $0.works)
		}.sorted {
			let order = $0.name.compare($1.name, options: [.caseInsensitive, .numeric], range: nil, locale: locale)
			return order == .orderedSame ? $0.code < $1.code : order == .orderedAscending
		}
	}
}
