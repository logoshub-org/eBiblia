// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

package org.logoshub.ebiblia

import java.util.concurrent.locks.ReentrantReadWriteLock
import kotlin.concurrent.read
import kotlin.concurrent.write
import java.util.Locale
import org.json.JSONArray
import org.json.JSONObject

/** One source of modules (a line of InstallMgr.conf). [type] is "HTTPS", "HTTP" or "FTP" (FTP cannot be used). */
data class EbSource(
    val caption: String, val type: String, val host: String, val directory: String, val uid: String, val packagePreference: Boolean,
) {
    /** Whether modules can be fetched from it (not FTP). */
    val usable: Boolean get() = !type.equals("FTP", ignoreCase = true)

    internal fun json(): String = JSONObject(mapOf(
        "caption" to caption, "protocol" to type, "host" to host, "directory" to directory, "uid" to uid,
        "packagePreference" to packagePreference)).toString()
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

/** A repository of USFM Bibles (the apps' Repositories.json): [catalogue] its catalogue's URL, [download] a Bible's with "{id}". */
data class EbUsfmRepository(
    val id: String, val caption: String, val format: String, val homepage: String?, val catalogue: String, val download: String,
    val details: String?,
) {
    /** The address of a Bible's download. */
    fun downloadURL(id: String): String = download.replace("{id}", id)

    /** The page about a Bible, or the repository's home page when it has none. */
    fun detailsURL(id: String): String? = details?.replace("{id}", id) ?: homepage

    internal fun json(): String = JSONObject().apply {
        put("id", id); put("caption", caption); put("format", format); put("homepage", homepage ?: JSONObject.NULL)
        put("catalogue", catalogue); put("download", download); put("details", details ?: JSONObject.NULL)
    }.toString()

    internal companion object {
        fun of(o: JSONObject) = EbUsfmRepository(
            o.getString("id"), o.text("caption") ?: o.getString("id"), o.text("format") ?: "usfm", o.text("homepage"),
            o.text("catalogue") ?: "", o.text("download") ?: "", o.text("details"))
    }
}

/**
 * The sources of modules, what a source offers compared with what is installed, installing and removing, and
 * the repositories of USFM Bibles. The HTTP is the app's: an [EbFetcher] (OkHttpFetcher) given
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
         * The installer for a folder (its InstallMgr.conf and each source's list of modules live there), fetching through
         * [fetcher]; the default sources are written when it has none, or when [resetSources] is true. Null when the folder
         * cannot be used.
         */
        fun open(directory: String, fetcher: EbFetcher?, resetSources: Boolean = false, status: StatusListener? = null): EbInstallManager? {
            val handle = try {
                EbNative.installerOpen(directory, fetcher)
            } catch (e: EbException) {
                return null
            }
            if (handle == 0L) return null
            val installer = EbInstallManager(handle, status)
            if (resetSources) installer.resetSources()
            return installer
        }

        /** The repositories of a Repositories.json (its text), or with null the apps' own list (eBible.org). */
        fun usfmRepositories(json: String? = null): List<EbUsfmRepository> =
            (EbNative.usfmRepositories(json).json() as? JSONArray).objects().map(EbUsfmRepository::of)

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

    fun sources(): List<EbSource> = (call { EbNative.installerSources(it).json() } as? JSONArray).objects().map {
        EbSource(it.getString("caption"), it.text("protocol") ?: "HTTPS", it.text("host") ?: "", it.text("directory") ?: "",
            it.text("uid") ?: "", it.optBoolean("packagePreference"))
    }

    /** Adds a source: false when there is one of that caption. */
    fun add(source: EbSource): Boolean = call { EbNative.installerAddSource(it, source.json()).json() } == true

    /** Removes the source of that caption and its list of modules: false when there is none. */
    fun remove(caption: String): Boolean = call { EbNative.installerRemoveSource(it, caption).json() } == true

    /** Writes the default sources in place of those kept. */
    fun resetSources() {
        call { EbNative.installerResetSources(it) }
    }

    // ---- Downloading

    /** The reader has been shown the disclaimer for downloading modules and agreed. */
    fun confirmDisclaimer() {
        disclaimerConfirmed = true
    }

    /** Adds CrossWire's repositories not yet among the sources, from its master list. 0 on success. */
    fun refreshSourceList(): Int = run { handle, progress -> EbNative.installerSync(handle, progress) }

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

    /** A repository's catalogue, by language in the reader's order and by title: the copy kept from the last download, or a fresh
     *  one when there is none or [refresh] is true. Throws [EbException]. */
    fun usfmCatalogue(repository: EbUsfmRepository, refresh: Boolean = false, locale: Locale = Locale.getDefault()):
        List<EbLanguageGroup<EbUsfmRecord>> = withHandle {
        val lists = EbNative.installerUsfmCatalogue(it, repository.json(), refresh, progress()).json() as? JSONArray
        EbLanguageGroup.list(lists, "bibles", locale, EbUsfmRecord::of)
    }

    /** The size in bytes of a Bible's download, when the server says. */
    fun usfmSize(repository: EbUsfmRepository, id: String): Long? =
        (call { EbNative.installerUsfmSize(it, repository.json(), id).json() } as? Number)?.toLong()

    /** Downloads a Bible a repository offers ([record], one of its catalogue's) and installs it into the library's USFM
     *  folder in place of an earlier copy. Throws [EbException] ([Eb.ERR_UNSUPPORTED] when it holds no book of the Bible). */
    fun installUsfm(repository: EbUsfmRepository, record: EbUsfmRecord, into: EbLibrary): EbUsfmBible = into.withHandle { library ->
        withHandle {
            val bible = EbNative.installerInstallUsfm(it, repository.json(), record.json(), library, progress()).json() as JSONObject
            EbUsfmBible.of(bible)
        }
    }
}
