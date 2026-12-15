// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia.okhttp

import java.io.File
import java.nio.file.Files
import java.util.concurrent.TimeUnit
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okio.Buffer
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import org.logoshub.ebiblia.Eb
import org.logoshub.ebiblia.EbException
import org.logoshub.ebiblia.EbNative
import org.logoshub.ebiblia.EbProgress

/** OkHttpFetcher against a local server, through the library's installer (the host build, tools/test_bindings.sh). */
class OkHttpFetcherTest {
    private val server = MockWebServer()
    private lateinit var root: File
    private var installer = 0L

    private val catalogue = """
        languageCode,translationId,languageName,languageNameInEnglish,title,description,Redistributable,Copyright,UpdateDate,OTbooks,NTbooks,DCbooks,textDirection,downloadable,shortTitle
        eng,eng-sample,English,English,Sample Bible,The sample,True,public domain,2026-12-02,2,1,0,ltr,True,SAMPLE
    """.trimIndent()

    @Before
    fun start() {
        server.start()
        root = Files.createTempDirectory("ebiblia-okhttp").toFile()
        installer = EbNative.installerOpen(root.path, null, OkHttpFetcher())
    }

    @After
    fun stop() {
        EbNative.installerClose(installer)
        server.shutdown()
        if (::root.isInitialized) root.deleteRecursively()
    }

    private fun repository(path: String) = JSONObject(mapOf(
        "id" to "test", "caption" to "Test", "format" to "usfm", "catalogue" to server.url(path).toString(),
        "download" to server.url("/{id}_usfm.zip").toString())).toString()

    private fun failure(status: Int, body: () -> Unit): JSONObject {
        try {
            body()
        } catch (e: EbException) {
            assertEquals(status, e.status)
            return JSONObject(String(e.json, Charsets.UTF_8))
        }
        fail("no EbException")
        throw AssertionError()
    }

    @Test
    fun aCatalogueFetched() {
        server.enqueue(MockResponse().setBody(catalogue))
        val languages = JSONArray(String(EbNative.installerUsfmCatalogue(installer, repository("/translations.csv"), true, null)))
        assertEquals("eng-sample", languages.getJSONObject(0).getJSONArray("bibles").getJSONObject(0).getString("id"))
        assertEquals("/translations.csv", server.takeRequest().path)
    }

    @Test
    fun anErrorStatusAndTheSize() {
        server.enqueue(MockResponse().setResponseCode(404))
        val failed = failure(Eb.ERR_FETCH) { EbNative.installerUsfmCatalogue(installer, repository("/none.csv"), true, null) }
        assertEquals(404, failed.getInt("httpStatus"))
        server.enqueue(MockResponse().setBody(Buffer().write(ByteArray(4321))))
        assertEquals("4321", String(EbNative.installerUsfmSize(installer, repository("/translations.csv"), "eng-sample")))
        assertEquals("GET", server.takeRequest().method)
        assertEquals("HEAD", server.takeRequest().method)
    }

    @Test
    fun aCancelStopsTheDownload() {
        // a slow body: the reader cancels once the first pieces are in (the library asks at each piece appended)
        server.enqueue(MockResponse().setBody(Buffer().write(ByteArray(512 * 1024))).throttleBody(64 * 1024, 50, TimeUnit.MILLISECONDS))
        var asked = 0
        val progress = object : EbProgress {
            override fun cancelled() = ++asked > 2
        }
        val started = System.nanoTime()
        failure(Eb.ERR_CANCELLED) { EbNative.installerUsfmCatalogue(installer, repository("/big.csv"), true, progress) }
        assertTrue("stopped early", (System.nanoTime() - started) / 1_000_000 < 350)
    }

    @Test
    fun anUnreachableServer() {
        val port = server.port
        server.shutdown()
        val failed = failure(Eb.ERR_FETCH) {
            EbNative.installerUsfmCatalogue(installer, JSONObject(mapOf(
                "id" to "test", "caption" to "Test", "format" to "usfm", "catalogue" to "http://127.0.0.1:$port/x.csv",
                "download" to "http://127.0.0.1:$port/{id}.zip")).toString(), true, null)
        }
        assertEquals(-10, failed.getInt("swordCode"))
    }
}
