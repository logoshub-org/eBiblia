// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The sources of SWORD modules and USFM Bibles (from the app's configuration, its lists, and the reader), what a source
// offers compared with what is installed, installing and removing. The HTTP is the app's: URLSession through
// URLSessionFetcher, given when the installer is opened, not registered for the process.

import Foundation

/// Somewhere to download from: a repository of SWORD modules, or a source of USFM Bibles.
public struct EbSource: Codable, Equatable, Identifiable {
	public enum Format: String, Codable {
		/// SWORD modules, in a repository laid out as CrossWire's are.
		case sword
		/// USFM Bibles, listed in a catalogue laid out as eBible.org's is.
		case usfm
	}

	/// Names it in the files; made from the caption when a source is added without one.
	public var id: String
	/// The name shown, one of a kind.
	public var caption: String
	public var format: Format
	/// A SWORD source's repository: the folder that holds mods.d.tar.gz.
	public var url: String?
	/// A USFM source's catalogue.
	public var catalogue: String?
	/// A USFM Bible's download, with "{id}" for the Bible's id.
	public var download: String?
	public var homepage: String?
	/// The page about a USFM Bible, with "{id}" for its id.
	public var details: String?

	/// A repository of SWORD modules.
	public static func sword(id: String = "", caption: String, url: String) -> EbSource {
		EbSource(id: id, caption: caption, format: .sword, url: url)
	}

	/// A source of USFM Bibles.
	public static func usfm(id: String = "", caption: String, catalogue: String, download: String, homepage: String? = nil,
	                        details: String? = nil) -> EbSource {
		EbSource(id: id, caption: caption, format: .usfm, catalogue: catalogue, download: download, homepage: homepage, details: details)
	}

	/// How it is fetched: "https", "http", or "ftp" (which cannot be used).
	public var scheme: String { (url ?? catalogue ?? "").components(separatedBy: "://").first?.lowercased() ?? "" }

	/// Whether it can be fetched from (not over FTP).
	public var usable: Bool { scheme == "https" || scheme == "http" }

	/// What a source is checked by: a SWORD repository's list of modules, or a USFM source's catalogue.
	public var indexURL: URL? {
		guard let url else { return catalogue.flatMap { URL(string: $0) } }
		return URL(string: url + (url.hasSuffix("/") ? "" : "/") + "mods.d.tar.gz")
	}

	/// The address of a USFM Bible's download.
	public func downloadURL(id: String) -> URL? { download.flatMap { URL(string: $0.replacingOccurrences(of: "{id}", with: id)) } }

	/// The page about a USFM Bible, or the source's home page when it has none.
	public func detailsURL(id: String) -> URL? {
		(details?.replacingOccurrences(of: "{id}", with: id) ?? homepage).flatMap { URL(string: $0) }
	}

	var json: String { (try? JSONEncoder().encode(self)).map { String(decoding: $0, as: UTF8.self) } ?? "{}" }
}

/// A module a source offers, against the copy installed here.
public struct EbOfferedModule: Equatable, Decodable {
	public enum Status: String, Decodable {
		/// Not installed.
		case new
		/// The source's version is newer than the installed copy's, older, or the same.
		case updated, older, same
	}

	/// Its facts, as the source's conf gives them; `locked` only when a key is still to be entered (installing over an unlocked copy
	/// keeps its key).
	public var info: EbModuleInfo
	public var status: Status

	private enum Key: CodingKey { case status }

	public init(info: EbModuleInfo, status: Status) {
		self.info = info
		self.status = status
	}

	public init(from decoder: Decoder) throws {
		info = try EbModuleInfo(from: decoder)
		status = try decoder.container(keyedBy: Key.self).decode(Status.self, forKey: .status)
	}
}

/// A source's modules of one kind, by language.
public struct EbOfferedKind: Equatable {
	public var kind: EbModuleKind
	public var languages: [EbLanguageGroup<EbOfferedModule>]
}

public final class EbInstallManager {

	/// The library's message ("update" while bytes arrive), the bytes in all and the bytes so far.
	public typealias StatusHandler = (_ message: String, _ total: UInt, _ completed: UInt) -> Void

	let handle: OpaquePointer
	private let lock = NSLock()
	private var status: StatusHandler?
	private var cancel: (() -> Bool)?
	private var confirmed = false

	/// Opens the installer for a folder (its sources.json and each source's list of modules live there), fetching through `fetcher`.
	/// `configuration` is the app's JSON (docs/API.md, "The sources' configuration"): the sources when none are kept yet, or when
	/// `resetSources` is true, and the lists `refreshSources` looks in for more; nil for the library's own. Nil when the folder cannot
	/// be used or the configuration cannot be read.
	public init?(directory: String, configuration: String? = nil, resetSources: Bool = false, fetcher: URLSessionFetcher = URLSessionFetcher(),
	             status: StatusHandler? = nil) {
		var opened: OpaquePointer?
		let result = fetcher.withFetcher { f in try? EbCall.json { eb_installer_open(directory, configuration, f, &opened, $0) } }
		guard result != nil, let opened else { return nil }
		handle = opened
		self.status = status
		if resetSources { _ = try? EbCall.json { eb_installer_reset_sources(opened, $0) } }
	}

	deinit { eb_installer_close(handle) }

	/// Who hears of the bytes as they arrive (whoever is showing progress; nil for none).
	public var statusHandler: StatusHandler? {
		get { lock.lock(); defer { lock.unlock() }; return status }
		set { lock.lock(); defer { lock.unlock() }; status = newValue }
	}

	/// Asked while a download runs whether the reader has cancelled it (nil: never).
	public var cancelHandler: (() -> Bool)? {
		get { lock.lock(); defer { lock.unlock() }; return cancel }
		set { lock.lock(); defer { lock.unlock() }; cancel = newValue }
	}

	private func progress() -> EbProgressHandler {
		let status = statusHandler, cancel = cancelHandler
		return EbProgressHandler(report: { done, total in status?("update", UInt(total), UInt(done)) }, cancelled: cancel)
	}

	/// The code for a failure: SWORD's, as the installer reports it (-1 cancelled, -2 timed out, -3 denied,
	/// -5 an HTTP error, -10 anything else), else eBiblia's status (`EB_ERR_*`).
	static func code(_ error: Error) -> Int {
		guard let error = error as? EbError else { return -10 }
		return error.swordCode ?? Int(error.status)
	}

	private func run(_ body: (UnsafePointer<eb_progress>, UnsafeMutablePointer<eb_buffer>) -> Int32) -> Int {
		guard disclaimerConfirmed else { return Self.refused }
		do {
			_ = try progress().with { p in try EbCall.json { body(p, $0) } }
			return 0
		} catch {
			return Self.code(error)
		}
	}

	/// What a download asked for before the reader agreed to the disclaimer returns.
	public static let refused = -1

	// MARK: Sources

	/// The sources, of both formats, in the order they were given.
	public var sources: [EbSource] { (try? EbCall.decode([EbSource].self) { eb_installer_sources(handle, $0) }) ?? [] }

	/// Adds a source: false when there is one of that caption, or it lacks an address its format needs.
	@discardableResult
	public func add(_ source: EbSource) -> Bool {
		(try? EbCall.object { eb_installer_add_source(handle, source.json, $0) }) as? Bool ?? false
	}

	/// Removes the source of that caption and what was fetched of its list: false when there is none.
	@discardableResult
	public func remove(caption: String) -> Bool {
		(try? EbCall.object { eb_installer_remove_source(handle, caption, $0) }) as? Bool ?? false
	}

	/// Writes the configuration's sources in place of those kept.
	public func resetSources() {
		_ = try? EbCall.json { eb_installer_reset_sources(handle, $0) }
	}

	// MARK: Downloading

	/// Whether the reader has agreed to downloading modules: until then nothing is fetched from a source (`refused`).
	public var disclaimerConfirmed: Bool {
		lock.lock()
		defer { lock.unlock() }
		return confirmed
	}

	/// The reader has been shown the disclaimer for downloading modules and agreed.
	public func confirmDisclaimer() {
		lock.lock()
		defer { lock.unlock() }
		confirmed = true
	}

	/// Brings in new sources: the configuration's, and those its lists name (CrossWire's list of repositories), fetched now. One that is
	/// there already is not added again. 0 on success; otherwise the code of the first list that could not be had, the others'
	/// sources being added all the same.
	public func refreshSources() -> Int {
		run { p, out in eb_installer_refresh_sources(handle, p, out) }
	}

	/// Downloads a source's list of modules. 0 on success; otherwise SWORD's code (-5 an HTTP error, -2 timed out, ...).
	public func refresh(sourceCaption caption: String) -> Int {
		run { p, out in eb_installer_refresh(handle, caption, p, out) }
	}

	/// What a refreshed source offers, for a download screen: its Bibles, commentaries, dictionaries and devotionals, in that order
	/// (a kind it has none of left out), each by language in the reader's order and by name, against the copies in `library`. Left out
	/// are the modules of no kind, and those SWORD calls "Cults / Unorthodox / Questionable Material"; one eBiblia does not read
	/// is there (`info.refused`). Nil before the source is refreshed.
	public func offered(sourceCaption caption: String, comparedWith library: EbLibrary, locale: Locale = .current) -> [EbOfferedKind]? {
		struct Kind: Decodable {
			var kind: EbModuleKind
			var languages: [EbLanguageList<EbOfferedModule>]
		}
		let kinds = try? EbCall.decode([Kind].self) { eb_installer_offered(handle, caption, library.handle, $0) }
		return kinds?.map { EbOfferedKind(kind: $0.kind, languages: EbLanguageList.groups($0.languages, in: locale)) }
	}

	/// Downloads and installs a module from a refreshed source into the library, replacing an older copy (a module eBiblia
	/// does not read is refused before anything is fetched). 0 on success.
	public func install(module name: String, sourceCaption caption: String, into library: EbLibrary) -> Int {
		guard disclaimerConfirmed else { return Self.refused }
		do {
			let data = try progress().with { p in try EbCall.json { eb_installer_install(handle, caption, name, library.handle, p, $0) } }
			let results = (try? JSONSerialization.jsonObject(with: data)) as? [[String: Any]] ?? []
			return results.contains { $0["name"] as? String == name && $0["installed"] as? Bool == true } ? 0 : Int(EB_ERR_UNSUPPORTED)
		} catch {
			return Self.code(error)
		}
	}

	/// Removes an installed module and its search index. 0 on success.
	public func uninstall(module name: String, from library: EbLibrary) -> Int {
		library.remove(module: name) ? 0 : Int(EB_ERR_NOT_FOUND)
	}

	// MARK: Modules a source offers, not yet installed

	/// One module a refreshed source offers, of any kind, against the copy in `library`; nil when it offers none of that name.
	public func offeredModule(_ name: String, sourceCaption caption: String, comparedWith library: EbLibrary) -> EbOfferedModule? {
		try? EbCall.decode(EbOfferedModule.self) { eb_installer_offered_module(handle, caption, name, library.handle, $0) }
	}

	/// A value from the conf of a module a refreshed source offers ("DistributionLicense", "About"), nil when it has none.
	public func offeredConfigEntry(_ key: String, module name: String, sourceCaption caption: String) -> String? {
		(try? EbCall.object { eb_installer_offered_config_entry(handle, caption, name, key, $0) }) as? String
	}

	/// Its About page as the source describes it, with the version installed beside it.
	public func offeredAbout(module name: String, sourceCaption caption: String, currentVersion: String? = nil) -> [EbAboutField] {
		EbLibrary.aboutFields(from: try? EbCall.object { eb_installer_offered_about(handle, caption, name, currentVersion, $0) })
	}

	// MARK: USFM Bibles

	/// A USFM source's catalogue, by language in the reader's order and by title: the copy kept from the last download, or a fresh one
	/// when there is none or `refresh` is true. Progress in bytes; throws `EbError`.
	public func usfmCatalogue(source: EbSource, refresh: Bool = false,
	                          locale: Locale = .current) throws -> [EbLanguageGroup<EbUsfmRecord>] {
		let lists = try progress().with { p in
			try EbCall.decode([EbLanguageList<EbUsfmRecord>].self) {
				eb_installer_usfm_catalogue(handle, source.json, refresh ? 1 : 0, p, $0)
			}
		}
		return EbLanguageList.groups(lists, in: locale)
	}

	/// The size in bytes of a Bible's download, when the server says.
	public func usfmSize(source: EbSource, id: String) -> Int64? {
		((try? EbCall.object { eb_installer_usfm_size(handle, source.json, id, $0) }) as? NSNumber)?.int64Value
	}

	/// Downloads a Bible a source offers (`record`, one of its catalogue's) and installs it into the library's USFM folder in place
	/// of an earlier copy. Progress in bytes; throws `EbError` (`EB_ERR_UNSUPPORTED` when the download holds no book of the Bible).
	public func installUsfm(source: EbSource, record: EbUsfmRecord, into library: EbLibrary) throws -> EbUsfmBible {
		let record = String(decoding: try JSONEncoder().encode(record), as: UTF8.self)
		return try progress().with { p in
			try EbCall.decode(EbUsfmBible.self) { eb_installer_install_usfm(handle, source.json, record, library.handle, p, $0) }
		}
	}
}
