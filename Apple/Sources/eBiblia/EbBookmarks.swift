// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The reader's bookmarks, and the folders they are in, kept in one file, the same on iOS and Android.

import Foundation

/// A place in a Bible, as the reader's records keep it (a bookmark's, a history entry's): a verse, or a run of verses in one
/// chapter.
public struct EbPlace: Codable, Equatable, Hashable {
	/// The OSIS id ("1Sam"), or the book's name where it has none.
	public var book: String
	public var chapter: Int
	public var firstVerse: Int
	public var lastVerse: Int

	public init(book: String, chapter: Int, firstVerse: Int, lastVerse: Int? = nil) {
		self.book = book
		self.chapter = chapter
		self.firstVerse = firstVerse
		self.lastVerse = max(lastVerse ?? firstVerse, firstVerse)
	}
}

/// A bookmark, or a folder of them.
public struct EbBookmarkItem: Equatable, Identifiable {
	public var id: String
	public var name: String
	/// The folder it is in; nil at the top.
	public var parent: String?
	/// A folder's highlight colour ("#RRGGBB"), or nil.
	public var colour: String?
	/// The place a bookmark marks; nil for a folder.
	public var reference: EbPlace?
	/// When it was made, and when a bookmark was last opened, to the second.
	public var added: Date
	public var accessed: Date

	public var isFolder: Bool { reference == nil }

	public init(id: String = UUID().uuidString, name: String, parent: String? = nil, colour: String? = nil,
	            reference: EbPlace? = nil, added: Date = Date(), accessed: Date? = nil) {
		self.id = id
		self.name = name
		self.parent = parent
		self.colour = colour
		self.reference = reference
		self.added = added
		self.accessed = accessed ?? added
	}
}

extension EbBookmarkItem: Codable {
	private enum Kind: String, Codable { case folder, bookmark }
	private enum Key: String, CodingKey { case id, type, name, parent, colour, reference, added, accessed }

	public init(from decoder: Decoder) throws {
		let values = try decoder.container(keyedBy: Key.self)
		let date = { Date(timeIntervalSince1970: TimeInterval(try values.decode(Int64.self, forKey: $0))) }
		id = try values.decode(String.self, forKey: .id)
		name = try values.decode(String.self, forKey: .name)
		parent = try values.decodeIfPresent(String.self, forKey: .parent)
		colour = try values.decodeIfPresent(String.self, forKey: .colour)
		reference = try values.decodeIfPresent(EbPlace.self, forKey: .reference)
		added = try date(.added)
		accessed = try date(.accessed)
	}

	public func encode(to encoder: Encoder) throws {
		var values = encoder.container(keyedBy: Key.self)
		try values.encode(id, forKey: .id)
		try values.encode(isFolder ? Kind.folder : .bookmark, forKey: .type)
		try values.encode(name, forKey: .name)
		try values.encodeIfPresent(parent, forKey: .parent)
		try values.encodeIfPresent(colour, forKey: .colour)
		try values.encodeIfPresent(reference, forKey: .reference)
		try values.encode(Int64(added.timeIntervalSince1970.rounded(.down)), forKey: .added)
		try values.encode(Int64(accessed.timeIntervalSince1970.rounded(.down)), forKey: .accessed)
	}
}

/// A verse a bookmark marks, in its folder's colour (nil when it has none).
public struct EbBookmarkMark: Equatable, Decodable {
	public var verse: Int
	public var colour: String?
}

/// Thrown when a name may not be used; nothing was changed.
public enum EbBookmarkRefusal: String, Error, Decodable {
	/// Another item in the folder has the name.
	case duplicate
	/// A folder's name holds ":::".
	case invalid
}

/// The bookmarks in a file. Every change is saved before it counts: one that cannot be throws `EbError` and changes nothing,
/// as does one that cannot be made. The Marks folder is always there, and bookmarks found at the top when the
/// file is opened go into it. May be used from any thread.
public final class EbBookmarks: @unchecked Sendable {
	/// The id of the Marks folder, which cannot be removed.
	public static let marksFolder = "marks"

	private let handle: OpaquePointer
	/// The file is a newer version's: there are no items, and nothing is saved over it.
	public let readOnly: Bool

	/// The bookmarks in `file`, with a Marks folder named `marksFolderName` when it has none. A file that is not bookmarks is
	/// kept beside its place (`<name>-unreadable.json`) and they start again. Throws when the file is there but cannot be read
	/// now: it is left as it is.
	public init(file: URL, marksFolderName: String) throws {
		var opened: OpaquePointer?
		_ = try EbCall.json { eb_bookmarks_open(file.path, marksFolderName, &opened, $0) }
		let handle = opened!
		self.handle = handle
		readOnly = (try? EbCall.object { eb_bookmarks_read_only(handle, $0) }) as? Bool ?? true
	}

	deinit { eb_bookmarks_close(handle) }

	private func items(_ body: (UnsafeMutablePointer<eb_buffer>) -> Int32) -> [EbBookmarkItem] {
		(try? EbCall.decode([EbBookmarkItem].self, body)) ?? []
	}

	/// Every item, a folder's children in their order.
	public var items: [EbBookmarkItem] { items { eb_bookmarks_items(handle, $0) } }

	public func item(_ id: String) -> EbBookmarkItem? {
		(try? EbCall.decode(EbBookmarkItem?.self) { eb_bookmarks_item(handle, id, $0) }) ?? nil
	}

	/// What a folder holds (the top, for nil), in order.
	public func children(of folder: String?) -> [EbBookmarkItem] { items { eb_bookmarks_children(handle, folder, $0) } }

	/// The folders from the top down to `folder`, itself included.
	public func path(to folder: String?) -> [EbBookmarkItem] { items { eb_bookmarks_path(handle, folder, $0) } }

	/// The verses of a chapter (`book` its OSIS id) that bookmarks mark, each once, in the colour of the first that marks it.
	public func marks(book: String, chapter: Int) -> [EbBookmarkMark] {
		(try? EbCall.decode([EbBookmarkMark].self) { eb_bookmarks_marks(handle, book, Int32(clamping: chapter), $0) }) ?? []
	}

	// MARK: Changes

	private struct Outcome: Decodable {
		var item: EbBookmarkItem?
		var refused: EbBookmarkRefusal?
	}

	private struct Changes: Encodable {
		var name: String
		var parent: String?
		var colour: String?
	}

	private static func json(_ value: some Encodable) throws -> String { String(decoding: try JSONEncoder().encode(value), as: UTF8.self) }

	private func outcome(_ body: (UnsafeMutablePointer<eb_buffer>) -> Int32) throws -> EbBookmarkItem {
		let outcome = try EbCall.decode(Outcome.self, body)
		if let refusal = outcome.refused { throw refusal }
		return outcome.item!
	}

	private func add(_ item: EbBookmarkItem) throws -> EbBookmarkItem {
		let json = try Self.json(item)
		return try outcome { eb_bookmarks_add(handle, json, $0) }
	}

	private func edit(_ id: String, _ changes: Changes) throws -> EbBookmarkItem {
		let json = try Self.json(changes)
		return try outcome { eb_bookmarks_edit(handle, id, json, $0) }
	}

	/// A new bookmark at the end of `folder` (the top, for nil). Throws `EbBookmarkRefusal` when the folder has that name.
	@discardableResult
	public func addBookmark(_ reference: EbPlace, name: String, in folder: String?) throws -> EbBookmarkItem {
		try add(EbBookmarkItem(name: name, parent: folder, reference: reference))
	}

	/// A new folder at the end of `parent` (the top, for nil). Throws `EbBookmarkRefusal` when the name may not be used.
	@discardableResult
	public func addFolder(name: String, colour: String?, in parent: String?) throws -> EbBookmarkItem {
		try add(EbBookmarkItem(name: name, parent: parent, colour: colour))
	}

	/// A bookmark's new name and folder; one that changes folder goes to the end of it. Throws `EbBookmarkRefusal`.
	@discardableResult
	public func editBookmark(_ id: String, name: String, folder: String?) throws -> EbBookmarkItem {
		try edit(id, Changes(name: name, parent: folder))
	}

	/// A folder's new name and colour. Throws `EbBookmarkRefusal`.
	@discardableResult
	public func editFolder(_ id: String, name: String, colour: String?) throws -> EbBookmarkItem {
		try edit(id, Changes(name: name, colour: colour))
	}

	/// A bookmark was opened: its last-opened date is now.
	public func opened(_ id: String) throws { _ = try EbCall.json { eb_bookmarks_opened(handle, id, $0) } }

	/// Removes an item, and with a folder all it holds. False for the Marks folder, which stays.
	@discardableResult
	public func remove(_ id: String) throws -> Bool { try EbCall.object { eb_bookmarks_remove(handle, id, $0) } as? Bool ?? false }

	/// Moves a child of `folder` from one place among its `children(of:)` to another.
	public func move(in folder: String?, from: Int, to: Int) throws {
		_ = try EbCall.json { eb_bookmarks_move(handle, folder, Int32(clamping: from), Int32(clamping: to), $0) }
	}

	/// Takes `items` in place of all there are, for a screen that keeps the bookmarks itself.
	public func replace(_ items: [EbBookmarkItem]) throws {
		let json = try Self.json(items)
		_ = try EbCall.json { eb_bookmarks_replace(handle, json, $0) }
	}
}
