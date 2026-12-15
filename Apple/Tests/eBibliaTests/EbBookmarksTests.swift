// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
import XCTest
import eBiblia

/// The bookmarks' API over the library. The file's own rules are tested in `crates/ebuserdata`.
final class EbBookmarksTests: XCTestCase {
	private var folder: URL!
	private var file: URL { folder.appendingPathComponent("EBBookmarks.json") }

	override func setUpWithError() throws {
		folder = FileManager.default.temporaryDirectory.appendingPathComponent("ebiblia-bookmarks-\(UUID().uuidString)")
		try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
	}

	override func tearDownWithError() throws { try? FileManager.default.removeItem(at: folder) }

	private func bookmarks() throws -> EbBookmarks { try EbBookmarks(file: file, marksFolderName: "Marks") }

	private func assertRefused(_ refusal: EbBookmarkRefusal, line: UInt = #line, _ body: () throws -> Void) {
		XCTAssertThrowsError(try body(), line: line) { XCTAssertEqual($0 as? EbBookmarkRefusal, refusal, line: line) }
	}

	private func assertFails(_ status: Int32, line: UInt = #line, _ body: () throws -> Void) {
		XCTAssertThrowsError(try body(), line: line) { XCTAssertEqual(($0 as? EbError)?.status, status, line: line) }
	}

	func testBookmarksAreAddedChangedAndKept() throws {
		var all: [EbBookmarkItem] = []
		var psalmsID = ""
		do {
			let bookmarks = try bookmarks()
			XCTAssertFalse(bookmarks.readOnly)
			XCTAssertEqual(bookmarks.items.map(\.id), [EbBookmarks.marksFolder])
			let psalms = try bookmarks.addFolder(name: "Psalms 詩篇 😀", colour: "#00FF00", in: nil)
			psalmsID = psalms.id
			XCTAssertTrue(psalms.isFolder)
			let place = EbPlace(book: "Ps", chapter: 23, firstVerse: 1, lastVerse: 3)
			let shepherd = try bookmarks.addBookmark(place, name: "Shepherd", in: psalms.id)
			XCTAssertFalse(shepherd.isFolder)
			XCTAssertEqual(shepherd.reference, place)
			XCTAssertEqual(shepherd.parent, psalms.id)
			assertRefused(.duplicate) { try bookmarks.addBookmark(place, name: "Shepherd", in: psalms.id) }
			assertRefused(.invalid) { try bookmarks.addFolder(name: "a:::b", colour: nil, in: nil) }
			XCTAssertEqual(bookmarks.marks(book: "Ps", chapter: 23).map(\.verse), [1, 2, 3])
			XCTAssertEqual(bookmarks.marks(book: "Ps", chapter: 23).first?.colour, "#00FF00")
			XCTAssertEqual(bookmarks.path(to: psalms.id), [psalms])
			let moved = try bookmarks.editBookmark(shepherd.id, name: "The Lord", folder: EbBookmarks.marksFolder)
			XCTAssertEqual(moved.parent, EbBookmarks.marksFolder)
			XCTAssertEqual(try bookmarks.editFolder(psalms.id, name: "Psalms", colour: nil).name, "Psalms")
			try bookmarks.opened(shepherd.id)
			try bookmarks.move(in: nil, from: 1, to: 0)
			XCTAssertEqual(bookmarks.children(of: nil).map(\.name), ["Psalms", "Marks"])
			all = bookmarks.items
		}
		let again = try bookmarks()
		XCTAssertEqual(again.items, all)
		let written = try Data(contentsOf: file)
		try again.replace(all)
		XCTAssertEqual(try Data(contentsOf: file), written, "given back whole, the file is the same")
		XCTAssertTrue(try again.remove(psalmsID))
		XCTAssertNil(again.item(psalmsID))
		XCTAssertFalse(try again.remove(EbBookmarks.marksFolder), "the Marks folder stays")
		assertFails(EB_ERR_NOT_FOUND) { try again.remove(psalmsID) }
	}

	func testANewerVersionsFileIsLeftAsItIs() throws {
		let newer = Data(#"{"version": 9, "items": []}"#.utf8)
		try newer.write(to: file)
		let bookmarks = try bookmarks()
		XCTAssertTrue(bookmarks.readOnly)
		XCTAssertTrue(bookmarks.items.isEmpty)
		assertFails(EB_ERR_UNSUPPORTED) { try bookmarks.addFolder(name: "a", colour: nil, in: nil) }
		XCTAssertEqual(try Data(contentsOf: file), newer)
	}

	func testAFileThatCannotBeReadNowIsAnError() throws {
		try FileManager.default.createDirectory(at: file, withIntermediateDirectories: true) // there, and not a file to read
		assertFails(EB_ERR_IO) { _ = try bookmarks() }
	}
}
