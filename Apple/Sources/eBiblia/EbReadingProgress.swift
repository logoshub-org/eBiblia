// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The days of a devotional or reading plan the reader has read, kept in one file, the same on iOS and Android.

import Foundation

/// A day of the Gregorian calendar, with its year: each year is read afresh.
public struct EbDay: Hashable, Comparable, Sendable {
	public var year: Int
	public var month: Int
	public var day: Int

	public init(year: Int, month: Int, day: Int) {
		self.year = year
		self.month = month
		self.day = day
	}

	/// The day `date` falls on in `timeZone`, in the Gregorian calendar whatever calendar the reader uses.
	public init(_ date: Date, in timeZone: TimeZone = .current) {
		var calendar = Calendar(identifier: .gregorian)
		calendar.timeZone = timeZone
		let parts = calendar.dateComponents([.year, .month, .day], from: date)
		self.init(year: parts.year!, month: parts.month!, day: parts.day!)
	}

	/// "2026-11-10".
	public var key: String { Self.padded(year, 4) + "-" + Self.padded(month, 2) + "-" + Self.padded(day, 2) }

	/// "11.10": how a devotional keys its entry for the day.
	public var entryKey: String { Self.padded(month, 2) + "." + Self.padded(day, 2) }

	/// "2026-11-10" read; nil when it is not one.
	public init?(key: String) {
		let parts = key.split(separator: "-", omittingEmptySubsequences: false)
		guard key.utf8.count == 10, parts.count == 3, let year = Int(parts[0]), let month = Int(parts[1]), let day = Int(parts[2])
		else { return nil }
		self.init(year: year, month: month, day: day)
	}

	private static func padded(_ number: Int, _ width: Int) -> String {
		let text = String(number)
		return String(repeating: "0", count: max(0, width - text.count)) + text
	}

	public static func < (a: EbDay, b: EbDay) -> Bool { (a.year, a.month, a.day) < (b.year, b.month, b.day) }
}

/// The reading progress in a file: the days read of each work, by its name. Every change is saved before it counts: one that cannot be throws
/// `EbError` and changes nothing. May be used from any thread.
public final class EbReadingProgress: @unchecked Sendable {
	private let handle: OpaquePointer
	/// The file is a newer version's: no day is read, and nothing is saved over it.
	public let readOnly: Bool

	/// The reading progress in `file` (PocketSword's `EBReadingProgress.json`); none there, none are read. A file that is not
	/// reading progress is kept beside its place (`<name>-unreadable.json`) and they start again. Throws when the file is there but
	/// cannot be read now: it is left as it is.
	public init(file: URL) throws {
		var opened: OpaquePointer?
		_ = try EbCall.json { eb_reading_progress_open(file.path, &opened, $0) }
		let handle = opened!
		self.handle = handle
		readOnly = (try? EbCall.object { eb_reading_progress_read_only(handle, $0) }) as? Bool ?? true
	}

	deinit { eb_reading_progress_close(handle) }

	public func isRead(_ day: EbDay, module: String) -> Bool {
		(try? EbCall.object { eb_reading_progress_is_read(handle, module, day.key, $0) }) as? Bool ?? false
	}

	/// The days of `module` read, in order.
	public func days(module: String) -> [EbDay] {
		((try? EbCall.decode([String].self) { eb_reading_progress_days(handle, module, $0) }) ?? []).compactMap(EbDay.init(key:))
	}

	public func count(module: String) -> Int {
		(try? EbCall.decode(Int.self) { eb_reading_progress_count(handle, module, $0) }) ?? 0
	}

	/// Marks `day` of `module` read or not. True when that changed it; a day already so is not saved again. Throws
	/// `EbError` (argument) for a day that is not one.
	@discardableResult
	public func setRead(_ read: Bool, day: EbDay, module: String) throws -> Bool {
		try EbCall.object { eb_reading_progress_set(handle, module, day.key, read ? 1 : 0, $0) } as? Bool ?? false
	}

	/// Forgets every day read of `module`, so that it can be read again from the start. True when there were any.
	@discardableResult
	public func clear(module: String) throws -> Bool {
		try EbCall.object { eb_reading_progress_clear(handle, module, $0) } as? Bool ?? false
	}
}
