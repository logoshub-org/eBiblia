// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
import XCTest
@testable import eBiblia

/// The XCFramework's C interface through Swift, on the Mac (tools/test_bindings.sh builds it first), with ebsword's fixture
/// modules (public domain, or our own) copied into a temporary library; and the URLSession fetcher against stubbed answers.
final class CEbibliaTests: XCTestCase {
	private static let repository = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
		.deletingLastPathComponent().deletingLastPathComponent()
	private var root: URL!
	private var library: OpaquePointer?

	override func setUpWithError() throws {
		root = FileManager.default.temporaryDirectory.appendingPathComponent("ebiblia-swift-\(UUID().uuidString)")
		let fixtures = Self.repository.appendingPathComponent("crates/ebsword/tests/fixtures")
		try FileManager.default.createDirectory(at: root.appendingPathComponent("library"), withIntermediateDirectories: true)
		for folder in ["mods.d", "modules"] {
			try FileManager.default.copyItem(at: fixtures.appendingPathComponent(folder),
			                                 to: root.appendingPathComponent("library/\(folder)"))
		}
		let opened = try EbCall.object { out in
			eb_library_open(root.appendingPathComponent("library").path, root.appendingPathComponent("usfm").path,
			                root.appendingPathComponent("indexes").path, &library, out)
		}
		XCTAssertNotNil(library)
		XCTAssertEqual((opened as? [String: Any])?["modules"] as? Int, 13)
	}

	override func tearDownWithError() throws {
		eb_library_close(library)
		try? FileManager.default.removeItem(at: root)
	}

	func testModulesAndReading() throws {
		XCTAssertFalse(EbCall.version.isEmpty)
		struct Module: Decodable { var name: String; var kind: String?; var locked: Bool }
		let modules = try EbCall.decode([Module].self) { eb_library_modules(library, $0) }
		XCTAssertEqual(modules.first { $0.name == "KJVZip" }?.kind, "bible")
		let chapter = try EbCall.table { eb_library_chapter(library, "KJVZip", "John", 3, $0) }
		XCTAssertEqual(chapter.columns, Int(EB_CHAPTER_COLUMNS))
		let sixteen = (0..<chapter.rows).first { chapter.cell($0, EB_CHAPTER_VERSE) == 16 }!
		XCTAssertTrue(chapter.string(sixteen, EB_CHAPTER_TEXT).contains(">loved</w>"))
		XCTAssertEqual(chapter.cell(sixteen, EB_CHAPTER_LINKED), 0)
		let keys = try EbCall.table { eb_library_keys(library, "DictZip", nil, $0) }
		XCTAssertGreaterThan(keys.rows, 0)
		let entry = try EbCall.object { eb_library_entry(library, "DictZip", keys.string(0, EB_KEY_TEXT), $0) } as! [String: Any]
		XCTAssertEqual(entry["key"] as? String, keys.string(0, EB_KEY_TEXT))
		let verses = try EbCall.table { eb_library_verse_texts(library, "KJVZip", "John", 3, $0) }
		let row = (0..<verses.rows).first { verses.cell($0, EB_VERSE_VERSE) == 16 }!
		XCTAssertTrue(verses.string(row, EB_VERSE_TEXT).hasPrefix("For God so loved the world"))
		let verse = try EbCall.object { eb_verses("III John 2", nil, nil, $0) } as! [[String: Any]]
		XCTAssertEqual(verse.first?["text"] as? String, "3 John 1:2")
	}

	func testFailuresThrow() throws {
		XCTAssertThrowsError(try EbCall.json { eb_library_module(library, "Nope𝔊", $0) }) { error in
			let error = error as! EbError
			XCTAssertEqual(error.status, EB_ERR_NOT_FOUND)
			XCTAssertEqual(error.name, "notFound")
			XCTAssertEqual(error.message, "no module Nope𝔊")
		}
	}

	func testAnIndexBuiltWithProgressAndCancelled() throws {
		let stop = EbProgressHandler(cancelled: { true })
		XCTAssertThrowsError(try stop.with { p in try EbCall.json { eb_library_build_index(library, "KJVZip", p, $0) } }) {
			XCTAssertEqual(($0 as! EbError).status, EB_ERR_CANCELLED)
		}
		var reports: [(UInt64, UInt64)] = []
		let progress = EbProgressHandler(report: { reports.append(($0, $1)) })
		_ = try progress.with { p in try EbCall.json { eb_library_build_index(library, "KJVZip", p, $0) } }
		XCTAssertEqual(reports.last?.0, reports.last?.1)
		let hits = try EbCall.table { eb_library_search(library, "KJVZip", "\"God so loved\"", 0, EB_RANGE_ALL, nil, nil, $0) }
		XCTAssertEqual(hits.rows, 1)
		XCTAssertEqual(hits.string(0, EB_HIT_BOOK), "John")
		XCTAssertEqual(hits.cell(0, EB_HIT_CHAPTER), 3)
		XCTAssertEqual(hits.cell(0, EB_HIT_VERSE), 16)
		XCTAssertEqual(hits.cell(0, EB_HIT_TITLE), 0)
		XCTAssertThrowsError(try EbCall.table { eb_library_search(library, "DictZip", "God", 0, EB_RANGE_ALL, nil, nil, $0) }) {
			XCTAssertEqual(($0 as! EbError).status, EB_ERR_UNSUPPORTED)
		}
	}

	// ---- The URLSession fetcher, against answers stubbed in URLSession itself

	final class Stub: URLProtocol {
		/// The body and status for each URL, and every request made.
		nonisolated(unsafe) static var answers: [String: (Int, Data)] = [:]
		nonisolated(unsafe) static var requests: [URLRequest] = []
		nonisolated(unsafe) static var delay: TimeInterval = 0

		override class func canInit(with request: URLRequest) -> Bool { true }
		override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
		override func startLoading() {
			Self.requests.append(request)
			let (status, body) = Self.answers[request.url!.absoluteString] ?? (404, Data())
			let headers = ["Content-Length": "\(body.count)"]
			let answer = { [self] in
				client?.urlProtocol(self, didReceive: HTTPURLResponse(url: request.url!, statusCode: status, httpVersion: "HTTP/1.1",
				                                                      headerFields: headers)!, cacheStoragePolicy: .notAllowed)
				if request.httpMethod != "HEAD" { client?.urlProtocol(self, didLoad: body) }
				client?.urlProtocolDidFinishLoading(self)
			}
			if Self.delay > 0 { DispatchQueue.global().asyncAfter(deadline: .now() + Self.delay, execute: answer) } else { answer() }
		}
		override func stopLoading() {}
	}

	private static let catalogue = """
		languageCode,translationId,languageName,languageNameInEnglish,title,description,Redistributable,Copyright,UpdateDate,OTbooks,NTbooks,DCbooks,textDirection,downloadable,shortTitle
		eng,eng-sample,English,English,Sample Bible,The sample,True,public domain,2026-12-02,2,1,0,ltr,True,SAMPLE

		"""

	func testDownloadsThroughURLSession() throws {
		Stub.answers = ["https://example.org/translations.csv": (200, Data(Self.catalogue.utf8)),
		                "https://example.org/eng-sample_usfm.zip": (200, Data(count: 1234))]
		Stub.requests = []
		Stub.delay = 0
		let configuration = URLSessionConfiguration.ephemeral
		configuration.protocolClasses = [Stub.self]
		weak var released: URLSessionFetcher?
		var installer: OpaquePointer?
		try {
			let fetcher = URLSessionFetcher(configuration: configuration)
			released = fetcher
			_ = try fetcher.withFetcher { f in
				try EbCall.json { eb_installer_open(root.appendingPathComponent("installer").path, nil, f, &installer, $0) }
			}
		}()
		XCTAssertNotNil(released, "the installer keeps the fetcher")
		func repository(_ catalogue: String) -> String {
			#"{"id": "test", "caption": "Test", "format": "usfm", "catalogue": "https://example.org/\#(catalogue)", "download": "https://example.org/{id}_usfm.zip"}"#
		}

		let languages = try EbCall.object { eb_installer_usfm_catalogue(installer, repository("translations.csv"), 1, nil, $0) } as! [[String: Any]]
		let bibles = languages.first?["bibles"] as? [[String: Any]]
		XCTAssertEqual(bibles?.first?["id"] as? String, "eng-sample")
		let size = try EbCall.object { eb_installer_usfm_size(installer, repository("translations.csv"), "eng-sample", $0) }
		XCTAssertEqual(size as? Int, 1234)
		XCTAssertEqual(Stub.requests.last?.httpMethod, "HEAD")

		XCTAssertThrowsError(try EbCall.json { eb_installer_usfm_catalogue(installer, repository("none.csv"), 1, nil, $0) }) {
			XCTAssertEqual(($0 as! EbError).httpStatus, 404)
			XCTAssertEqual(($0 as! EbError).swordCode, -5)
		}

		// a slow answer, cancelled while it is awaited
		Stub.delay = 1
		let started = Date()
		let cancel = EbProgressHandler(cancelled: { Date().timeIntervalSince(started) > 0.1 })
		XCTAssertThrowsError(try cancel.with { p in
			try EbCall.json { eb_installer_usfm_catalogue(installer, repository("translations.csv"), 1, p, $0) }
		}) { XCTAssertEqual(($0 as! EbError).status, EB_ERR_CANCELLED) }
		XCTAssertLessThan(Date().timeIntervalSince(started), 0.9, "stopped without waiting for the answer")

		eb_installer_close(installer)
		XCTAssertNil(released, "the installer let the fetcher go")
	}
}
