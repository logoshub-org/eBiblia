// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
@_exported import CEbiblia

/// A call of eBiblia's C interface that failed: its status (`EB_ERR_*`) and what its JSON says.
public struct EbError: Error, Equatable, CustomStringConvertible {
	public var status: Int32
	/// "notFound", "locked", "fetch", ... (the header's names).
	public var name: String
	public var message: String
	/// For a download: SWORD's code for the failure (-1 cancelled, -2 timed out, -3 denied, -5 an HTTP error, -10 other).
	public var swordCode: Int?
	public var httpStatus: Int?

	public init(status: Int32, json: Data) {
		self.status = status
		let object = (try? JSONSerialization.jsonObject(with: json)) as? [String: Any] ?? [:]
		name = object["error"] as? String ?? "unknown"
		message = object["message"] as? String ?? String(decoding: json, as: UTF8.self)
		swordCode = object["swordCode"] as? Int
		httpStatus = object["httpStatus"] as? Int
	}

	public var description: String { "eBiblia \(name) (\(status)): \(message)" }
}

/// Calls eBiblia's C functions: each fills a buffer with JSON and returns a status.
public enum EbCall {
	/// The JSON a call gives, its buffer freed; throws `EbError` when it fails.
	public static func json(_ body: (UnsafeMutablePointer<eb_buffer>) -> Int32) throws -> Data {
		var buffer = eb_buffer(data: nil, len: 0)
		let status = body(&buffer)
		defer { eb_buffer_free(&buffer) }
		let data = buffer.data.map { Data(bytes: $0, count: buffer.len) } ?? Data("null".utf8)
		guard status == EB_OK else { throw EbError(status: status, json: data) }
		return data
	}

	/// The table a bulky call gives (a chapter, a dictionary's keys, the verses' text, search hits), read in place; throws
	/// `EbError` when it fails.
	public static func table(_ body: (UnsafeMutablePointer<eb_buffer>) -> Int32) throws -> EbTable {
		var buffer = eb_buffer(data: nil, len: 0)
		let status = body(&buffer)
		guard status == EB_OK else {
			defer { eb_buffer_free(&buffer) }
			throw EbError(status: status, json: buffer.data.map { Data(bytes: $0, count: buffer.len) } ?? Data())
		}
		return EbTable(taking: buffer)
	}

	/// The status of a call whose JSON is not wanted.
	static func status(_ body: (UnsafeMutablePointer<eb_buffer>) -> Int32) -> Int32 {
		var buffer = eb_buffer(data: nil, len: 0)
		defer { eb_buffer_free(&buffer) }
		return body(&buffer)
	}

	/// A call's JSON decoded as `T`.
	public static func decode<T: Decodable>(_ type: T.Type, _ body: (UnsafeMutablePointer<eb_buffer>) -> Int32) throws -> T {
		try JSONDecoder().decode(T.self, from: json(body))
	}

	/// A call's JSON as Foundation's objects (dictionaries, arrays, strings, numbers, NSNull).
	public static func object(_ body: (UnsafeMutablePointer<eb_buffer>) -> Int32) throws -> Any {
		try JSONSerialization.jsonObject(with: json(body), options: [.fragmentsAllowed])
	}

	/// The library's version.
	public static var version: String { String(cString: eb_version()) }
}

/// What a long call reports to and asks whether to stop, on the thread that made the call.
public final class EbProgressHandler {
	public var report: ((_ done: UInt64, _ total: UInt64) -> Void)?
	public var cancelled: (() -> Bool)?

	public init(report: ((_ done: UInt64, _ total: UInt64) -> Void)? = nil, cancelled: (() -> Bool)? = nil) {
		self.report = report
		self.cancelled = cancelled
	}

	/// Runs `body` with an `eb_progress` over this handler, valid while it runs.
	public func with<T>(_ body: (UnsafePointer<eb_progress>) throws -> T) rethrows -> T {
		var progress = eb_progress(
			context: Unmanaged.passUnretained(self).toOpaque(),
			report: { context, done, total in
				Unmanaged<EbProgressHandler>.fromOpaque(context!).takeUnretainedValue().report?(done, total)
			},
			cancelled: { context in
				(Unmanaged<EbProgressHandler>.fromOpaque(context!).takeUnretainedValue().cancelled?() ?? false) ? 1 : 0
			})
		return try withExtendedLifetime(self) { try body(&progress) }
	}
}

extension Optional where Wrapped == EbProgressHandler {
	/// Runs `body` with the handler's `eb_progress`, or null when there is none.
	public func with<T>(_ body: (UnsafePointer<eb_progress>?) throws -> T) rethrows -> T {
		switch self {
		case .some(let handler): return try handler.with { try body($0) }
		case .none: return try body(nil)
		}
	}
}

/// A bulky result laid out flat (the header's `eb_table`): rows of numbers, and the UTF-8 text their string cells point
/// into, read where the library put them; the buffer is freed with the table. A string is two cells, its start and length.
/// The columns are the header's: `EB_CHAPTER_*`, `EB_KEY_*`, `EB_VERSE_*`, `EB_HIT_*`, `EB_MARK_*`.
public final class EbTable {
	private var buffer: eb_buffer
	public let rows: Int
	public let columns: Int
	private let cells: UnsafeRawPointer
	private let text: UnsafeRawPointer

	init(taking buffer: eb_buffer) {
		self.buffer = buffer
		let base = UnsafeRawPointer(buffer.data!)
		rows = Int(base.load(as: UInt32.self))
		columns = Int(base.load(fromByteOffset: 4, as: UInt32.self))
		cells = base + 8
		text = cells + 4 * rows * columns
		precondition(8 + 4 * rows * columns <= buffer.len, "a table's cells are within its buffer")
	}

	deinit { eb_buffer_free(&buffer) }

	/// A number cell.
	@inline(__always)
	public func cell(_ row: Int, _ column: Int32) -> Int {
		precondition(row >= 0 && row < rows && column >= 0 && Int(column) < columns)
		return Int(cells.load(fromByteOffset: 4 * (row * columns + Int(column)), as: UInt32.self))
	}

	/// A string: the cell at `column` and the next (start and length in the text).
	public func string(_ row: Int, _ column: Int32) -> String {
		let start = cell(row, column), length = cell(row, column + 1)
		return String(decoding: UnsafeRawBufferPointer(start: text + start, count: length), as: UTF8.self)
	}
}
