// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

package org.logoshub.ebiblia

import java.util.concurrent.locks.ReentrantReadWriteLock
import kotlin.concurrent.read
import kotlin.concurrent.write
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

/** What a source offers, compared with what is installed; [info] its facts as the source's conf gives them. */
data class EbRemoteModule(
    val name: String, val description: String, val category: String, val language: String, val version: String, val status: Status,
    val info: EbModuleInfo? = null,
) {
    enum class Status { NEW, UPDATED, OLDER, SAME }
}

/**
 * A module a refreshed source offers, as its conf there describes it: what a download screen shows before the module is installed
 * (its markup, size, licence, About page).
 */
class EbRemoteModuleFacts internal constructor(
    val info: EbModuleInfo,
    /** Enciphered and offered without a key, and not installed with one (installing keeps the key entered). */
    val locked: Boolean,
    private val entry: (String) -> String?,
) {
    /** An entry of the module's conf ("SourceType", "InstallSize", "DataPath", "About"), or null when it has none. */
    fun configEntry(key: String): String? = entry(key)
}

/** A repository of USFM Bibles (the apps' Repositories.json): [catalogue] its catalogue's URL, [download] a Bible's with "{id}". */
data class EbUsfmRepository(
    val id: String, val caption: String, val format: String, val homepage: String?, val catalogue: String, val download: String,
    val details: String?,
) {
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
    fun syncConfig(): Int = run { handle, progress -> EbNative.installerSync(handle, progress) }

    /** Fetches the source's list of modules. 0 on success; otherwise SWORD's code (-5 an HTTP error, -2 timed out, ...). */
    fun refresh(caption: String): Int = run { handle, progress -> EbNative.installerRefresh(handle, caption, progress) }

    /** The modules a refreshed source offers, by name, each compared with the installed copy in [comparedWith]. */
    fun modules(caption: String, comparedWith: EbLibrary): List<EbRemoteModule> {
        val offered = comparedWith.withHandle { library -> call { EbNative.installerOffered(it, caption, library).json() } }
        return (offered as? JSONArray).objects().map { o ->
            val info = EbModuleInfo.of(o)
            val status = when (o.text("status")) {
                "new" -> EbRemoteModule.Status.NEW
                "updated" -> EbRemoteModule.Status.UPDATED
                "older" -> EbRemoteModule.Status.OLDER
                else -> EbRemoteModule.Status.SAME
            }
            // the conf's Category, or the module's type when it has none, as SWORD's list of a source's modules gave it
            EbRemoteModule(info.name, info.description, info.category ?: info.type, info.language ?: "", info.version ?: "", status, info)
        }
    }

    /**
     * The facts of a module a refreshed source offers, for [body], or null when the source has no such module (or has not been
     * refreshed). [library] is where it would be installed: a key entered there unlocks it.
     */
    fun <T> withRemoteModule(module: String, caption: String, library: EbLibrary? = null, body: (EbRemoteModuleFacts) -> T): T? {
        val json = call { EbNative.installerOfferedModule(it, caption, module).json() } as? JSONObject ?: return null
        val info = EbModuleInfo.of(json)
        val unlockedHere = library?.info(module)?.let { it.encrypted && !it.locked } ?: false
        return body(EbRemoteModuleFacts(info, info.locked && !unlockedHere) { key ->
            call { EbNative.installerOfferedConfigEntry(it, caption, module, key).json() } as? String
        })
    }

    /** The module's About page as the source describes it, with the version installed beside it. */
    fun about(module: String, caption: String, currentVersion: String? = null): List<EbAboutField> =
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

    /** A repository's catalogue, a JSON array of records with the apps' EBUSFMTranslation keys: the copy kept from the last
     *  download, or a fresh one when there is none or [refresh] is true. Throws [EbException]. */
    fun usfmCatalogue(repository: EbUsfmRepository, refresh: Boolean = false): String = withHandle {
        String(EbNative.installerUsfmCatalogue(it, repository.json(), refresh, progress()), Charsets.UTF_8)
    }

    /** The size in bytes of a Bible's download, when the server says. */
    fun usfmSize(repository: EbUsfmRepository, id: String): Long? =
        (call { EbNative.installerUsfmSize(it, repository.json(), id).json() } as? Number)?.toLong()

    /** Downloads a Bible a repository offers ([record], one of its catalogue's, as JSON) and installs it into the library's USFM
     *  folder in place of an earlier copy. Throws [EbException] ([Eb.ERR_UNSUPPORTED] when it holds no book of the Bible). */
    fun installUsfm(repository: EbUsfmRepository, record: String, into: EbLibrary): EbUsfmBible = into.withHandle { library ->
        withHandle {
            val bible = EbNative.installerInstallUsfm(it, repository.json(), record, library, progress()).json() as JSONObject
            EbUsfmBible.of(bible)
        }
    }
}
