// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package org.logoshub.ebiblia

import java.util.concurrent.locks.ReentrantReadWriteLock
import kotlin.concurrent.read
import kotlin.concurrent.write
import java.util.Locale
import org.json.JSONArray
import org.json.JSONObject

/**
 * Somewhere to download from: a repository of SWORD modules ([url], the folder that holds mods.d.tar.gz), or a source of USFM Bibles
 * ([catalogue]; [download] and [details] with "{id}" for a Bible's id). [caption] is the name shown, one of a kind; [id] names
 * it in the files, and is made from the caption when a source is added without one.
 */
data class EbSource(
    val id: String, val caption: String, val format: Format, val url: String? = null, val catalogue: String? = null,
    val download: String? = null, val homepage: String? = null, val details: String? = null,
) {
    enum class Format {
        /** SWORD modules, in a repository laid out as CrossWire's are. */
        SWORD,
        /** USFM Bibles, listed in a catalogue laid out as eBible.org's is. */
        USFM,
    }

    /** How it is fetched: "https", "http", or "ftp" (which cannot be used). */
    val scheme: String get() = (url ?: catalogue ?: "").substringBefore("://").lowercase(Locale.ROOT)

    /** Whether it can be fetched from (not over FTP). */
    val usable: Boolean get() = scheme == "https" || scheme == "http"

    /** What a source is checked by: a SWORD repository's list of modules, or a USFM source's catalogue. */
    val indexURL: String? get() = url?.let { it.trimEnd('/') + "/mods.d.tar.gz" } ?: catalogue

    /** The address of a USFM Bible's download. */
    fun downloadURL(id: String): String? = download?.replace("{id}", id)

    /** The page about a USFM Bible, or the source's home page when it has none. */
    fun detailsURL(id: String): String? = details?.replace("{id}", id) ?: homepage

    internal fun json(): String = JSONObject().apply {
        put("id", id); put("caption", caption); put("format", format.name.lowercase(Locale.ROOT))
        // a null value is left out
        put("url", url); put("catalogue", catalogue); put("download", download); put("homepage", homepage); put("details", details)
    }.toString()

    companion object {
        /** A repository of SWORD modules. */
        fun sword(caption: String, url: String, id: String = "") = EbSource(id, caption, Format.SWORD, url = url)

        /** A source of USFM Bibles. */
        fun usfm(caption: String, catalogue: String, download: String, homepage: String? = null, details: String? = null, id: String = "") =
            EbSource(id, caption, Format.USFM, catalogue = catalogue, download = download, homepage = homepage, details = details)

        internal fun of(o: JSONObject) = EbSource(
            o.getString("id"), o.getString("caption"), Format.valueOf(o.getString("format").uppercase(Locale.ROOT)), o.text("url"),
            o.text("catalogue"), o.text("download"), o.text("homepage"), o.text("details"))
    }
}

/** A module a source offers, against the copy installed here. */
data class EbOfferedModule(
    /** Its facts, as the source's conf gives them; `locked` only when a key is still to be entered (installing over an unlocked
     *  copy keeps its key). */
    val info: EbModuleInfo,
    val status: Status,
) {
    enum class Status {
        /** Not installed. */
        NEW,
        /** The source's version is newer than the installed copy's, older, or the same. */
        UPDATED, OLDER, SAME,
    }

    internal companion object {
        fun of(o: JSONObject) =
            EbOfferedModule(EbModuleInfo.of(o), Status.entries.first { it.name.equals(o.getString("status"), ignoreCase = true) })
    }
}

/** A source's modules of one kind, by language. */
data class EbOfferedKind(val kind: EbModuleKind, val languages: List<EbLanguageGroup<EbOfferedModule>>)

/**
 * The sources of SWORD modules and USFM Bibles (from the app's configuration, its lists, and the reader), what a source
 * offers compared with what is installed, installing and removing. The HTTP is the app's: an [EbFetcher] (OkHttpFetcher) given
 * when it is opened. Long calls run on the calling thread: call them off the main thread. Close it when done.
 */
class EbInstallManager private constructor(private var handle: Long, @Volatile var status: StatusListener?) : AutoCloseable {
    /** The library's message ("update" while bytes arrive), and the bytes in all and so far. */
    fun interface StatusListener {
        fun onStatus(message: String?, total: Long, completed: Long)
    }

    companion object {
        /** What a download asked for before the reader agreed to the disclaimer returns. */
        const val REFUSED = -1

        /**
         * The installer for a folder (its sources.json and each source's list of modules live there), fetching through
         * [fetcher]. [configuration] is the app's JSON (docs/API.md, "The sources' configuration"): the sources when none are kept
         * yet, or when [resetSources] is true, and the lists [refreshSources] looks in for more; null for the library's own. Null
         * when the folder cannot be used or the configuration cannot be read.
         */
        fun open(directory: String, fetcher: EbFetcher?, configuration: String? = null, resetSources: Boolean = false,
                 status: StatusListener? = null): EbInstallManager? {
            val handle = try {
                EbNative.installerOpen(directory, configuration, fetcher)
            } catch (e: EbException) {
                return null
            }
            if (handle == 0L) return null
            val installer = EbInstallManager(handle, status)
            if (resetSources) installer.resetSources()
            return installer
        }

        /** The code for a failure: SWORD's, as the installer reports it (-1 cancelled, -2 timed out, -3 denied,
         *  -5 an HTTP error, -10 anything else), else eBiblia's status ([Eb]'s ERR_ constants). */
        internal fun code(e: EbException): Int {
            val json = try {
                JSONObject(String(e.json, Charsets.UTF_8))
            } catch (_: Exception) {
                null
            }
            return json?.takeIf { it.has("swordCode") && !it.isNull("swordCode") }?.getInt("swordCode") ?: e.status
        }
    }

    private val open = ReentrantReadWriteLock()

    /** Asked while a download runs whether the reader has cancelled it (null: never). */
    @Volatile
    var cancelled: (() -> Boolean)? = null

    /** Whether the reader has agreed to downloading modules: until then nothing is fetched from a source ([REFUSED]). */
    @Volatile
    var disclaimerConfirmed: Boolean = false
        private set

    /** Closes the installer once the calls running on it are done (its fetcher is let go); it must not be used again. */
    override fun close() = open.write {
        if (handle != 0L) {
            EbNative.installerClose(handle)
            handle = 0
        }
    }

    private fun <T> withHandle(body: (Long) -> T): T = open.read {
        check(handle != 0L) { "the installer is closed" }
        body(handle)
    }

    private fun <T> call(body: (Long) -> T): T? = withHandle {
        try {
            body(it)
        } catch (e: EbException) {
            null
        }
    }

    private fun progress(): EbProgress {
        val listener = status
        val stop = cancelled
        return object : EbProgress {
            override fun report(done: Long, total: Long) {
                listener?.onStatus("update", total, done)
            }

            override fun cancelled(): Boolean = stop?.invoke() ?: false
        }
    }

    /** 0, or the failure's code. */
    private fun run(body: (Long, EbProgress) -> Unit): Int {
        if (!disclaimerConfirmed) return REFUSED
        return withHandle {
            try {
                body(it, progress())
                0
            } catch (e: EbException) {
                code(e)
            }
        }
    }

    // ---- Sources

    /** The sources, of both formats, in the order they were given. */
    fun sources(): List<EbSource> =
        (call { EbNative.installerSources(it).json() } as? JSONArray).objects().map(EbSource::of)

    /** Adds a source: false when there is one of that caption, or it lacks an address its format needs. */
    fun add(source: EbSource): Boolean = call { EbNative.installerAddSource(it, source.json()).json() } == true

    /** Removes the source of that caption and what was fetched of its list: false when there is none. */
    fun remove(caption: String): Boolean = call { EbNative.installerRemoveSource(it, caption).json() } == true

    /** Writes the configuration's sources in place of those kept. */
    fun resetSources() {
        call { EbNative.installerResetSources(it) }
    }

    // ---- Downloading

    /** The reader has been shown the disclaimer for downloading modules and agreed. */
    fun confirmDisclaimer() {
        disclaimerConfirmed = true
    }

    /** Brings in new sources: the configuration's, and those its lists name (CrossWire's list of repositories), fetched now. One that
     *  is there already is not added again. 0 on success; otherwise the code of the first list that could not be had, the others'
     *  sources being added all the same. */
    fun refreshSources(): Int = run { handle, progress -> EbNative.installerRefreshSources(handle, progress) }

    /** Fetches the source's list of modules. 0 on success; otherwise SWORD's code (-5 an HTTP error, -2 timed out, ...). */
    fun refresh(caption: String): Int = run { handle, progress -> EbNative.installerRefresh(handle, caption, progress) }

    /** What a refreshed source offers, for a download screen: its Bibles, commentaries, dictionaries and devotionals, in that order
     *  (a kind it has none of left out), each by language in the reader's order and by name, against the copies in
     *  [comparedWith]. Left out are the modules of no kind, and those SWORD calls "Cults / Unorthodox / Questionable Material"; one
     *  eBiblia does not read is there (its `refused` says why). Null before the source is refreshed. */
    fun offered(caption: String, comparedWith: EbLibrary, locale: Locale = Locale.getDefault()): List<EbOfferedKind>? {
        val kinds = comparedWith.withHandle { library -> call { EbNative.installerOffered(it, caption, library).json() } }
            as? JSONArray ?: return null
        return kinds.objects().map { o ->
            EbOfferedKind(EbModuleKind.entries.first { it.json == o.getString("kind") },
                EbLanguageGroup.list(o.optJSONArray("languages"), "modules", locale, EbOfferedModule::of))
        }
    }

    /** One module a refreshed source offers, of any kind, against the copy in [comparedWith]; null when it offers none of that
     *  name. */
    fun offeredModule(module: String, caption: String, comparedWith: EbLibrary): EbOfferedModule? =
        (comparedWith.withHandle { library -> call { EbNative.installerOfferedModule(it, caption, module, library).json() } }
            as? JSONObject)?.let(EbOfferedModule::of)

    /** A value from the conf of a module a refreshed source offers ("DistributionLicense", "About"), null when it has none. */
    fun offeredConfigEntry(module: String, caption: String, key: String): String? =
        call { EbNative.installerOfferedConfigEntry(it, caption, module, key).json() } as? String

    /** Its About page as the source describes it, with the version installed beside it. */
    fun offeredAbout(module: String, caption: String, currentVersion: String? = null): List<EbAboutField> =
        EbAboutField.list(call { EbNative.installerOfferedAbout(it, caption, module, currentVersion).json() })

    /** Downloads and installs a module of a refreshed source into the library, replacing an older copy (one eBiblia does not
     *  read is refused before anything is fetched). 0 on success. */
    fun install(module: String, caption: String, into: EbLibrary): Int {
        if (!disclaimerConfirmed) return REFUSED
        return into.withHandle { library ->
            withHandle {
                try {
                    val results = EbNative.installerInstall(it, caption, module, library, progress()).json() as? JSONArray
                    if (results.objects().any { r -> r.optString("name") == module && r.optBoolean("installed") }) 0 else Eb.ERR_UNSUPPORTED
                } catch (e: EbException) {
                    code(e)
                }
            }
        }
    }

    /** Removes an installed module and its search index. 0 on success. */
    fun uninstall(module: String, from: EbLibrary): Int = if (from.remove(module)) 0 else Eb.ERR_NOT_FOUND

    // ---- USFM Bibles

    /** A USFM source's catalogue, by language in the reader's order and by title: the copy kept from the last download, or a fresh
     *  one when there is none or [refresh] is true. Throws [EbException]. */
    fun usfmCatalogue(source: EbSource, refresh: Boolean = false, locale: Locale = Locale.getDefault()):
        List<EbLanguageGroup<EbUsfmRecord>> = withHandle {
        val lists = EbNative.installerUsfmCatalogue(it, source.json(), refresh, progress()).json() as? JSONArray
        EbLanguageGroup.list(lists, "bibles", locale, EbUsfmRecord::of)
    }

    /** The size in bytes of a Bible's download, when the server says. */
    fun usfmSize(source: EbSource, id: String): Long? =
        (call { EbNative.installerUsfmSize(it, source.json(), id).json() } as? Number)?.toLong()

    /** Downloads a Bible a source offers ([record], one of its catalogue's) and installs it into the library's USFM
     *  folder in place of an earlier copy. Throws [EbException] ([Eb.ERR_UNSUPPORTED] when it holds no book of the Bible). */
    fun installUsfm(source: EbSource, record: EbUsfmRecord, into: EbLibrary): EbUsfmBible = into.withHandle { library ->
        withHandle {
            val bible = EbNative.installerInstallUsfm(it, source.json(), record.json(), library, progress()).json() as JSONObject
            EbUsfmBible.of(bible)
        }
    }
}
