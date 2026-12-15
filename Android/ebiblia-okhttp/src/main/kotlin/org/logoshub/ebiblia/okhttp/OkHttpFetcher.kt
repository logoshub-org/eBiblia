// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia.okhttp

import java.io.IOException
import java.io.InterruptedIOException
import java.net.SocketTimeoutException
import java.util.concurrent.TimeUnit
import javax.net.ssl.SSLException
import okhttp3.OkHttpClient
import okhttp3.Request
import org.logoshub.ebiblia.Eb
import org.logoshub.ebiblia.EbFetchCall
import org.logoshub.ebiblia.EbFetcher

/**
 * eBiblia's downloads through OkHttp: the system's certificate trust and the app's network security
 * config, proxies as the client has them. The body goes to the library as it arrives, with progress, and a cancel stops
 * the request. Give it when opening the installer: `EbNative.installerOpen(folder, OkHttpFetcher())`.
 */
class OkHttpFetcher(client: OkHttpClient = OkHttpClient()) : EbFetcher {
    private val client = client.newBuilder()
        .connectTimeout(TIMEOUT_SECONDS, TimeUnit.SECONDS)
        .readTimeout(TIMEOUT_SECONDS, TimeUnit.SECONDS)
        .build()

    override fun fetch(url: String, call: EbFetchCall): Int {
        val request = try {
            Request.Builder().url(url).build()
        } catch (e: IllegalArgumentException) {
            call.fail("not a URL: $url")
            return Eb.FETCH_FAILED
        }
        val http = client.newCall(request)
        try {
            http.execute().use { response ->
                if (response.code == 401 || response.code == 403) return Eb.FETCH_DENIED
                if (!response.isSuccessful) return response.code.takeIf { it >= 400 } ?: Eb.FETCH_FAILED
                val body = response.body ?: run { call.fail("no body"); return Eb.FETCH_FAILED }
                val total = body.contentLength()
                val buffer = ByteArray(64 * 1024)
                val source = body.byteStream()
                var done = 0L
                while (true) {
                    val n = source.read(buffer)
                    if (n < 0) break
                    if (!call.append(buffer, n)) { http.cancel(); return Eb.FETCH_CANCELLED }
                    done += n
                    call.progress(done, total)
                }
                return Eb.FETCH_OK
            }
        } catch (e: SocketTimeoutException) {
            return Eb.FETCH_TIMED_OUT
        } catch (e: InterruptedIOException) {
            return if (http.isCanceled()) Eb.FETCH_CANCELLED else Eb.FETCH_TIMED_OUT
        } catch (e: SSLException) {
            call.fail(e.toString())
            return Eb.FETCH_DENIED
        } catch (e: IOException) {
            if (http.isCanceled()) return Eb.FETCH_CANCELLED
            call.fail(e.toString())
            return Eb.FETCH_FAILED
        }
    }

    override fun size(url: String): Long = try {
        client.newCall(Request.Builder().url(url).head().build()).execute().use { response ->
            if (response.isSuccessful) response.header("Content-Length")?.toLongOrNull() ?: -1 else -1
        }
    } catch (e: Exception) {
        -1
    }

    private companion object {
        const val TIMEOUT_SECONDS = 30L
    }
}
