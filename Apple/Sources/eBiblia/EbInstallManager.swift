// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// The sources of modules, what a source offers compared with what is installed, installing and removing,
// and the repositories of USFM Bibles. The HTTP is the app's: URLSession through
// URLSessionFetcher, given when the installer is opened, not registered for the process.

import Foundation

public final class EbInstallManager {

	public struct Source: Equatable {
		public var caption: String
		/// "HTTPS", "HTTP" or "FTP" (FTP cannot be used).
		public var type: String
		public var host: String
		public var directory: String
		public var uid: String
		/// packages/<module>.zip is tried first.
		public var packagePreference: Bool

		public init(caption: String, type: String, host: String, directory: String, uid: String, packagePreference: Bool) {
			self.caption = caption
			self.type = type
			self.host = host
			self.directory = directory
			self.uid = uid
			self.packagePreference = packagePreference
		}

		/// Whether modules can be fetched from it (not FTP).
		public var usable: Bool { type.uppercased() != "FTP" }

		var json: String {
			let object: [String: Any] = ["caption": caption, "protocol": type, "host": host, "directory": directory, "uid": uid,
			                             "packagePreference": packagePreference]
			return (try? JSONSerialization.data(withJSONObject: object)).map { String(decoding: $0, as: UTF8.self) } ?? "{}"
		}
	}

	/// What a source offers, compared with what is installed.
	public struct RemoteModule: Equatable {
		public enum Status: String { case new, updated, older, same }
		public var name: String
		public var description: String
		/// The conf's Category ("Daily Devotional"), or its type ("Biblical Texts") when it has none, as SWORD gave it.
		public var category: String
		public var language: String
		public var version: String
		public var status: Status
		/// Its facts, as the source's conf gives them.
		public var info: EbModuleInfo
	}

	/// What a module offers to its About page and download screen, from a source: its facts and its conf.
	public struct ModuleFacts {
		public var info: EbModuleInfo
		/// A value from its conf ("SourceType", "InstallSize", "DataPath", "About"), nil when it has none.
		public var config: (String) -> String?
		/// Enciphered and offered without a key, and not installed here with one (installing keeps the key entered).
		public var locked: Bool
	}

	/// The library's message ("update" while bytes arrive), the bytes in all and the bytes so far.
	public typealias StatusHandler = (_ message: String, _ total: UInt, _ completed: UInt) -> Void

	let handle: OpaquePointer
	private let lock = NSLock()
	private var status: StatusHandler?
	private var cancel: (() -> Bool)?
	private var confirmed = false

	/// Opens the installer for a folder (its InstallMgr.conf and each source's list of modules live there), fetching
	/// through `fetcher`. The default sources are written when the file is missing, or when `resetSources` is true. Nil when
	/// the folder cannot be used.
	public init?(directory: String, resetSources: Bool = false, fetcher: URLSessionFetcher = URLSessionFetcher(),
	             status: StatusHandler? = nil) {
		var opened: OpaquePointer?
		let result = fetcher.withFetcher { f in try? EbCall.json { eb_installer_open(directory, f, &opened, $0) } }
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

	public var sources: [Source] {
		((try? EbCall.object { eb_installer_sources(handle, $0) }) as? [[String: Any]] ?? []).compactMap { source in
			guard let caption = source["caption"] as? String else { return nil }
			return Source(caption: caption, type: source["protocol"] as? String ?? "HTTPS", host: source["host"] as? String ?? "",
			              directory: source["directory"] as? String ?? "", uid: source["uid"] as? String ?? "",
			              packagePreference: source["packagePreference"] as? Bool ?? false)
		}
	}

	/// Adds a source: false when there is one of that caption.
	@discardableResult
	public func add(_ source: Source) -> Bool {
		(try? EbCall.object { eb_installer_add_source(handle, source.json, $0) }) as? Bool ?? false
	}

	/// Removes the source of that caption and its list of modules: false when there is none.
	@discardableResult
	public func remove(caption: String) -> Bool {
		(try? EbCall.object { eb_installer_remove_source(handle, caption, $0) }) as? Bool ?? false
	}

	/// Writes the default sources in place of those kept.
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

	/// Adds CrossWire's repositories not yet among the sources, from its master list. 0 on success.
	public func refreshSourceList() -> Int {
		run { p, out in eb_installer_sync(handle, p, out) }
	}

	/// Downloads a source's list of modules. 0 on success; otherwise SWORD's code (-5 an HTTP error, -2 timed out, ...).
	public func refresh(sourceCaption caption: String) -> Int {
		run { p, out in eb_installer_refresh(handle, caption, p, out) }
	}

	/// The modules a refreshed source offers, by name, each compared with the installed copy in `library`.
	public func modules(sourceCaption caption: String, comparedWith library: EbLibrary) -> [RemoteModule] {
		guard let data = try? EbCall.json({ eb_installer_offered(handle, caption, library.handle, $0) }),
		      let objects = (try? JSONSerialization.jsonObject(with: data)) as? [[String: Any]],
		      let infos = try? JSONDecoder().decode([EbModuleInfo].self, from: data) else { return [] }
		return zip(objects, infos).map { object, info in
			// the conf's Category, or the module's type when it has none, as SWORD's list of a source's modules gave it
			RemoteModule(name: info.name, description: info.description, category: info.category ?? info.type, language: info.language ?? "",
			             version: info.version ?? "", status: (object["status"] as? String).flatMap(RemoteModule.Status.init) ?? .same,
			             info: info)
		}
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

	/// Removes an installed module, its search index and its dictionary keys. 0 on success.
	public func uninstall(module name: String, from library: EbLibrary) -> Int {
		library.remove(module: name) ? 0 : Int(EB_ERR_NOT_FOUND)
	}

	// MARK: Modules a source offers, not yet installed

	/// The facts of a module a refreshed source offers, or nil when it offers none of that name. `library` is where it would
	/// be installed (a key entered there unlocks it).
	public func withRemoteFacts<T>(module name: String, sourceCaption caption: String, library: EbLibrary,
	                               _ body: (ModuleFacts) -> T) -> T? {
		guard let info = try? EbCall.decode(EbModuleInfo.self, { eb_installer_offered_module(handle, caption, name, $0) }) else { return nil }
		let installed = library.info(forModule: name)
		let unlockedHere = installed.map { $0.encrypted && !$0.locked } ?? false
		let facts = ModuleFacts(info: info, config: { [handle] key in
			(try? EbCall.object { eb_installer_offered_config_entry(handle, caption, name, key, $0) }) as? String
		}, locked: info.locked && !unlockedHere)
		return body(facts)
	}

	/// The module's About page as the source describes it, with the version installed beside it.
	public func about(forRemoteModule name: String, sourceCaption caption: String, currentVersion: String?) -> [EbAboutField] {
		EbLibrary.aboutFields(from: try? EbCall.object { eb_installer_offered_about(handle, caption, name, currentVersion, $0) })
	}

	/// The module's About fields as the source describes it, as `EbLibrary.aboutFields(forModule:)` gives an installed one's.
	public func aboutFields(forRemoteModule name: String, sourceCaption caption: String, currentVersion: String?) -> [[String: Any]] {
		EbLibrary.dictionaries(about(forRemoteModule: name, sourceCaption: caption, currentVersion: currentVersion))
	}

	// MARK: USFM Bibles

	/// A repository of USFM Bibles (the apps' Repositories.json).
	public struct UsfmRepository: Codable, Equatable {
		public var id: String
		public var caption: String
		public var format: String
		public var homepage: String?
		/// The catalogue's URL.
		public var catalogue: String
		/// A Bible's download, with "{id}" for its id.
		public var download: String
		public var details: String?

		var json: String { (try? JSONEncoder().encode(self)).map { String(decoding: $0, as: UTF8.self) } ?? "{}" }
	}

	/// The repositories of a Repositories.json (its text), or with nil the apps' own list (eBible.org).
	public static func usfmRepositories(json: String? = nil) -> [UsfmRepository] {
		(try? EbCall.decode([UsfmRepository].self) { eb_usfm_repositories(json, $0) }) ?? []
	}

	/// A repository's catalogue, a JSON array of records with the apps' EBUSFMTranslation keys: the copy kept from the last
	/// download, or a fresh one when there is none or `refresh` is true. Progress in bytes; throws `EbError`.
	public func usfmCatalogue(repository: UsfmRepository, refresh: Bool = false) throws -> Data {
		try progress().with { p in try EbCall.json { eb_installer_usfm_catalogue(handle, repository.json, refresh ? 1 : 0, p, $0) } }
	}

	/// The size in bytes of a Bible's download, when the server says.
	public func usfmSize(repository: UsfmRepository, id: String) -> Int64? {
		((try? EbCall.object { eb_installer_usfm_size(handle, repository.json, id, $0) }) as? NSNumber)?.int64Value
	}

	/// Downloads a Bible a repository offers (`record`, one of its catalogue's, as JSON) and installs it into the library's
	/// USFM folder in place of an earlier copy. Progress in bytes; throws `EbError` (`EB_ERR_UNSUPPORTED` when the download
	/// holds no book of the Bible).
	public func installUSFM(repository: UsfmRepository, record: Data, into library: EbLibrary) throws -> EbUsfmBible {
		let record = String(decoding: record, as: UTF8.self)
		let data = try progress().with { p in
			try EbCall.json { eb_installer_install_usfm(handle, repository.json, record, library.handle, p, $0) }
		}
		guard let bible = EbUsfmBible(json: try JSONSerialization.jsonObject(with: data)) else {
			throw EbError(status: EB_ERR_CORRUPT, json: data)
		}
		return bible
	}
}
