// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The places the reader has read, most recent first, kept in one file, the same on iOS and Android.

import Foundation

/// One place in the history.
public struct EbHistoryEntry: Equatable {
	public var reference: EbPlace
	/// The work it was read in, by its name; nil in an entry kept without one.
	public var module: String?
	/// When it was read, to the second; nil when it is not known.
	public var date: Date?

	public init(reference: EbPlace, module: String?, date: Date?) {
		self.reference = reference
		self.module = module
		self.date = date
	}
}

extension EbHistoryEntry: Codable {
	private enum Key: String, CodingKey { case reference, module, date }

	public init(from decoder: Decoder) throws {
		let values = try decoder.container(keyedBy: Key.self)
		reference = try values.decode(EbPlace.self, forKey: .reference)
		module = try values.decodeIfPresent(String.self, forKey: .module)
		date = try values.decodeIfPresent(Int64.self, forKey: .date).map { Date(timeIntervalSince1970: TimeInterval($0)) }
	}

	public func encode(to encoder: Encoder) throws {
		var values = encoder.container(keyedBy: Key.self)
		try values.encode(reference, forKey: .reference)
		try values.encodeIfPresent(module, forKey: .module)
		try values.encodeIfPresent(date.map { Int64($0.timeIntervalSince1970.rounded(.down)) }, forKey: .date)
	}
}

/// The history in a file: at most `maxEntries` places, most recent first. Every change is saved before it counts: one that
/// cannot be throws `EbError` and changes nothing. May be used from any thread.
public final class EbHistory: @unchecked Sendable {
	/// The most places the history keeps.
	public static let maxEntries = 100

	private let handle: OpaquePointer
	/// The file is a newer version's: there are no entries, and nothing is saved over it.
	public let readOnly: Bool

	/// The history in `file`; none there, it is empty. A file that is not a history is kept beside its place
	/// (`<name>-unreadable.json`) and it starts again. Throws when the file is there but cannot be read now: it is left as it is.
	public init(file: URL) throws {
		var opened: OpaquePointer?
		_ = try EbCall.json { eb_history_open(file.path, &opened, $0) }
		let handle = opened!
		self.handle = handle
		readOnly = (try? EbCall.object { eb_history_read_only(handle, $0) }) as? Bool ?? true
	}

	deinit { eb_history_close(handle) }

	/// Most recent first.
	public var entries: [EbHistoryEntry] { (try? EbCall.decode([EbHistoryEntry].self) { eb_history_entries(handle, $0) }) ?? [] }

	private static func json(_ value: some Encodable) throws -> String { String(decoding: try JSONEncoder().encode(value), as: UTF8.self) }

	/// The reader is at `reference` in `module`, now: it goes to the top. The same place in the same work moves up and is not
	/// repeated (an entry without a work is the place in any); past `maxEntries`, the oldest goes.
	public func add(_ reference: EbPlace, module: String?) throws {
		let json = try Self.json(reference)
		_ = try EbCall.json { eb_history_add(handle, json, module, $0) }
	}

	/// Removes the entry at `index` (0 the most recent).
	public func remove(at index: Int) throws { _ = try EbCall.json { eb_history_remove(handle, Int32(clamping: index), $0) } }

	public func clear() throws { _ = try EbCall.json { eb_history_clear(handle, $0) } }
}
