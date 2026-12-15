// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
import XCTest
import eBiblia

/// The history's and the reading progress's API over the library. The files' own rules are tested in `crates/ebuserdata`.
final class EbHistoryTests: XCTestCase {
	private var folder: URL!

	override func setUpWithError() throws {
		folder = FileManager.default.temporaryDirectory.appendingPathComponent("ebiblia-history-\(UUID().uuidString)")
		try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
	}

	override func tearDownWithError() throws { try? FileManager.default.removeItem(at: folder) }

	private func assertFails(_ status: Int32, line: UInt = #line, _ body: () throws -> Void) {
		XCTAssertThrowsError(try body(), line: line) { XCTAssertEqual(($0 as? EbError)?.status, status, line: line) }
	}

	func testAPlaceReadGoesToTheTopAndIsKept() throws {
		let file = folder.appendingPathComponent("EBHistory.json")
		let john = EbPlace(book: "John", chapter: 3, firstVerse: 16)
		do {
			let history = try EbHistory(file: file)
			XCTAssertFalse(history.readOnly)
			XCTAssertTrue(history.entries.isEmpty)
			try history.add(john, module: "KJV")
			try history.add(EbPlace(book: "Gen", chapter: 1, firstVerse: 1), module: nil)
			try history.add(john, module: "KJV")
			XCTAssertEqual(history.entries.map(\.reference.book), ["John", "Gen"], "the same place moves up")
			XCTAssertEqual(history.entries[0].module, "KJV")
			XCTAssertEqual(history.entries[0].date?.timeIntervalSinceNow ?? -100, 0, accuracy: 5)
			XCTAssertNil(history.entries[1].module)
			assertFails(EB_ERR_ARGUMENT) { try history.add(EbPlace(book: "John", chapter: 0, firstVerse: 1), module: nil) }
			try history.remove(at: 1)
			assertFails(EB_ERR_ARGUMENT) { try history.remove(at: 1) }
		}
		let history = try EbHistory(file: file)
		XCTAssertEqual(history.entries.map(\.reference), [john])
		XCTAssertEqual(history.entries.map(\.module), ["KJV"])
		try history.clear()
		XCTAssertTrue(try EbHistory(file: file).entries.isEmpty)
	}

	func testANewerVersionsHistoryIsLeftAsItIs() throws {
		let file = folder.appendingPathComponent("EBHistory.json")
		let newer = Data(#"{"version": 9, "entries": []}"#.utf8)
		try newer.write(to: file)
		let history = try EbHistory(file: file)
		XCTAssertTrue(history.readOnly)
		assertFails(EB_ERR_UNSUPPORTED) { try history.clear() }
		XCTAssertEqual(try Data(contentsOf: file), newer)
	}

	func testADayIsGregorianAndKeyedAsTheFileAndTheDevotionalsKeyIt() throws {
		var utc = Calendar(identifier: .gregorian)
		utc.timeZone = TimeZone(identifier: "UTC")!
		let date = utc.date(from: DateComponents(year: 2026, month: 2, day: 3, hour: 23))!
		XCTAssertEqual(EbDay(date, in: TimeZone(identifier: "UTC")!), EbDay(year: 2026, month: 2, day: 3))
		XCTAssertEqual(EbDay(date, in: TimeZone(identifier: "Australia/Sydney")!).day, 4, "the reader's own day")
		XCTAssertEqual(EbDay(year: 999, month: 1, day: 9).key, "0999-01-09")
		XCTAssertEqual(EbDay(year: 2026, month: 2, day: 3).entryKey, "02.03")
		XCTAssertEqual(EbDay(key: "2026-11-10"), EbDay(year: 2026, month: 11, day: 10))
		XCTAssertNil(EbDay(key: "2026-11-1"))
		XCTAssertNil(EbDay(key: "today"))
	}

	func testTheReadingProgressAreMarkedAndKept() throws {
		let file = folder.appendingPathComponent("EBReadingProgress.json")
		let (day, next) = (EbDay(year: 2026, month: 11, day: 10), EbDay(year: 2026, month: 11, day: 11))
		do {
			let days = try EbReadingProgress(file: file)
			XCTAssertFalse(days.readOnly)
			XCTAssertTrue(try days.setRead(true, day: next, module: "MCheyne"))
			XCTAssertTrue(try days.setRead(true, day: day, module: "MCheyne"))
			XCTAssertFalse(try days.setRead(true, day: day, module: "MCheyne"), "already read")
			XCTAssertTrue(try days.setRead(true, day: day, module: "Daily"))
			XCTAssertTrue(days.isRead(day, module: "MCheyne"))
			XCTAssertFalse(days.isRead(EbDay(year: 2027, month: 11, day: 10), module: "MCheyne"), "each year afresh")
			XCTAssertEqual(days.days(module: "MCheyne"), [day, next])
			XCTAssertEqual(days.count(module: "MCheyne"), 2)
			assertFails(EB_ERR_ARGUMENT) { try days.setRead(true, day: EbDay(year: 2026, month: 2, day: 30), module: "M") }
		}
		let days = try EbReadingProgress(file: file)
		XCTAssertEqual(days.count(module: "MCheyne"), 2)
		XCTAssertTrue(try days.clear(module: "MCheyne"))
		XCTAssertFalse(try days.clear(module: "MCheyne"))
		XCTAssertEqual(days.count(module: "Daily"), 1, "another work keeps its days")
	}
}
