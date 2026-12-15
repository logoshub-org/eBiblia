// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

/// eBiblia's downloads through URLSession: the system's certificate trust, proxies and VPNs, Low Data
/// Mode and cellular limits. The library asks for one URL at a time on the thread that called the installer; this fetches it
/// completely, reporting the bytes as they arrive and stopping when the reader cancels, and gives the body to the library.
///
/// Give it when opening the installer: `URLSessionFetcher().withFetcher { eb_installer_open(folder, $0, &installer, &out) }`;
/// the installer keeps it until it is closed.
public final class URLSessionFetcher {
	private let session: URLSession
	private let timeout: TimeInterval

	/// `configuration` is URLSession's (a test's may stub requests); `timeout` is each request's, without data arriving.
	public init(configuration: URLSessionConfiguration = .default, timeout: TimeInterval = 30) {
		session = URLSession(configuration: configuration)
		self.timeout = timeout
	}

	deinit { session.finishTasksAndInvalidate() }

	/// Runs `body` with an `eb_fetcher` over this fetcher; the installer it is given to keeps the fetcher (and lets it go
	/// through `release` when it is closed, or when it could not be opened).
	public func withFetcher<T>(_ body: (UnsafePointer<eb_fetcher>) throws -> T) rethrows -> T {
		var fetcher = eb_fetcher(
			context: Unmanaged.passRetained(self).toOpaque(),
			fetch: { context, url, call in
				let fetcher = Unmanaged<URLSessionFetcher>.fromOpaque(context!).takeUnretainedValue()
				return fetcher.fetch(String(cString: url!), call: call!)
			},
			size: { context, url in
				Unmanaged<URLSessionFetcher>.fromOpaque(context!).takeUnretainedValue().size(String(cString: url!))
			},
			release: { context in
				Unmanaged<URLSessionFetcher>.fromOpaque(context!).release()
			})
		return try body(&fetcher)
	}

	/// Fetches `url` for the library: `EB_FETCH_OK` with the body given, another `EB_FETCH_*`, or an HTTP error status.
	func fetch(_ url: String, call: OpaquePointer) -> Int32 {
		guard let address = URL(string: url) else {
			eb_fetch_fail(call, "not a URL: \(url)")
			return EB_FETCH_FAILED
		}
		var request = URLRequest(url: address)
		request.timeoutInterval = timeout
		let done = DispatchSemaphore(value: 0)
		var body: Data?
		var response: URLResponse?
		var failure: Error?
		let task = session.dataTask(with: request) { data, answer, error in
			body = data
			response = answer
			failure = error
			done.signal()
		}
		task.resume()
		// the bytes so far, and the reader's cancel, while the request runs: on this thread, as the library asks
		var cancelled = false
		while done.wait(timeout: .now() + .milliseconds(50)) == .timedOut {
			if !cancelled, eb_fetch_cancelled(call) != 0 {
				task.cancel()
				cancelled = true
			}
			eb_fetch_progress(call, UInt64(max(task.countOfBytesReceived, 0)), task.countOfBytesExpectedToReceive)
		}
		if cancelled || (failure as? URLError)?.code == .cancelled { return EB_FETCH_CANCELLED }
		if let failure = failure as? URLError {
			switch failure.code {
			case .timedOut:
				return EB_FETCH_TIMED_OUT
			case .userAuthenticationRequired, .serverCertificateUntrusted, .serverCertificateHasBadDate,
			     .serverCertificateNotYetValid, .serverCertificateHasUnknownRoot, .clientCertificateRejected,
			     .clientCertificateRequired, .secureConnectionFailed:
				eb_fetch_fail(call, failure.localizedDescription)
				return EB_FETCH_DENIED
			default:
				eb_fetch_fail(call, failure.localizedDescription)
				return EB_FETCH_FAILED
			}
		}
		if let failure {
			eb_fetch_fail(call, failure.localizedDescription)
			return EB_FETCH_FAILED
		}
		if let status = (response as? HTTPURLResponse)?.statusCode, status >= 400 { return Int32(status) }
		let data = body ?? Data()
		let appended = data.withUnsafeBytes { bytes in
			eb_fetch_append(call, bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count)
		}
		if appended != EB_OK { return EB_FETCH_CANCELLED }
		eb_fetch_progress(call, UInt64(data.count), Int64(data.count))
		return EB_FETCH_OK
	}

	/// The size of what `url` would give (an HTTP HEAD), or -1 when the server does not say.
	func size(_ url: String) -> Int64 {
		guard let address = URL(string: url) else { return -1 }
		var request = URLRequest(url: address)
		request.httpMethod = "HEAD"
		request.timeoutInterval = timeout
		let done = DispatchSemaphore(value: 0)
		var length: Int64 = -1
		session.dataTask(with: request) { _, response, error in
			if error == nil, let http = response as? HTTPURLResponse, http.statusCode < 400 {
				length = http.expectedContentLength
			}
			done.signal()
		}.resume()
		done.wait()
		return length
	}
}
