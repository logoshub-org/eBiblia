// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Where modules and Bibles are downloaded from. Nothing here names a server: the sources, and the lists in which more
//! are looked for, come from a JSON file (`Configuration`), the app's own or the library's `sources.json`. The reader's
//! sources are kept in the same form (`Sources`, `sources.json` in the installer's folder): those of the configuration at
//! first, then those added by hand or found in a list. The sources of an older version's `InstallMgr.conf`
//! (`docs/SWORD-FORMAT.md` §10) are read once, so that they carry over.

use std::io;
use std::path::{Path, PathBuf};

use ebmodules::Conf;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The version of the JSON form this library reads and writes.
const VERSION: i64 = 1;

/// Somewhere to download from, of either format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// Names it in the files: the folder a SWORD source's list of modules is kept in, an installed Bible's record.
    #[serde(default)]
    pub id: String,
    /// The name shown on the download screens, one of a kind.
    pub caption: String,
    #[serde(flatten)]
    pub offers: Offers,
}

/// What a source offers, and where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "format", rename_all = "lowercase")]
pub enum Offers {
    /// SWORD modules, in a repository laid out as CrossWire's are.
    Sword {
        /// The repository's folder, which holds `mods.d.tar.gz`.
        url: String,
    },
    /// USFM Bibles, listed in a catalogue laid out as eBible.org's is.
    Usfm {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        homepage: Option<String>,
        /// The list of what it offers (CSV).
        catalogue: String,
        /// The address of one download; `{id}` is the Bible's id.
        download: String,
        /// The address of a page about one Bible, if there is one; `{id}` is the Bible's id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        details: Option<String>,
    },
}

/// An address's scheme, in lower case, and what follows it.
fn split_url(url: &str) -> Option<(String, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    (!rest.trim_start_matches('/').is_empty()).then(|| (scheme.to_ascii_lowercase(), rest))
}

fn is_web(url: &str) -> bool {
    split_url(url).is_some_and(|(scheme, _)| scheme == "https" || scheme == "http")
}

impl Source {
    /// A repository of SWORD modules.
    pub fn sword(id: &str, caption: &str, url: &str) -> Source {
        Source { id: id.into(), caption: caption.into(), offers: Offers::Sword { url: url.into() } }
    }

    pub fn is_sword(&self) -> bool {
        matches!(self.offers, Offers::Sword { .. })
    }

    /// Whether it can be fetched from: not over FTP, which the platforms' HTTP has not got.
    pub fn usable(&self) -> bool {
        match &self.offers {
            Offers::Sword { url } => is_web(url),
            Offers::Usfm { catalogue, download, .. } => is_web(catalogue) && is_web(download),
        }
    }

    /// The address of `path` in a SWORD repository (`mods.d.tar.gz`, `packages/KJV.zip`); none for one that cannot be
    /// fetched from, or of USFM Bibles.
    pub fn url(&self, path: &str) -> Option<String> {
        match &self.offers {
            Offers::Sword { url } if is_web(url) => {
                Some(format!("{}/{}", url.trim_end_matches('/'), path.trim_start_matches('/')))
            }
            _ => None,
        }
    }

    /// The address of a USFM Bible's download.
    pub fn download_url(&self, bible: &str) -> Option<String> {
        match &self.offers {
            Offers::Usfm { download, .. } => Some(download.replace("{id}", bible)),
            Offers::Sword { .. } => None,
        }
    }

    /// The page about a USFM Bible: the source's page for it, or else its home page.
    pub fn details_url(&self, bible: &str) -> Option<String> {
        match &self.offers {
            Offers::Usfm { details, homepage, .. } => {
                details.as_ref().map(|d| d.replace("{id}", bible)).or_else(|| homepage.clone())
            }
            Offers::Sword { .. } => None,
        }
    }

    /// Where it is, however it is fetched and written: two sources of one place are the same.
    fn place(&self) -> (bool, String) {
        let url = match &self.offers {
            Offers::Sword { url } => url,
            Offers::Usfm { catalogue, .. } => catalogue,
        };
        let rest = split_url(url).map_or(url.as_str(), |(_, rest)| rest);
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        (self.is_sword(), format!("{}/{}", host.to_ascii_lowercase(), path.trim_matches('/')))
    }

    /// What is wrong with it, if anything. The caption is written in installed modules' confs, a line each.
    fn problem(&self) -> Option<&'static str> {
        if self.caption.trim().is_empty() || self.caption.chars().any(char::is_control) {
            return Some("a source needs a caption of one line");
        }
        match &self.offers {
            Offers::Sword { url } if split_url(url).is_none() => Some("a SWORD source needs the URL of its repository"),
            Offers::Usfm { catalogue, download, .. } if !is_web(catalogue) || !is_web(download) => {
                Some("a USFM source needs the URLs of its catalogue and its downloads")
            }
            Offers::Usfm { download, .. } if !download.contains("{id}") => {
                Some("a USFM source's download needs {id} where the Bible's id goes")
            }
            _ => None,
        }
    }
}

/// `id` as the name of a folder or file: it may have come from a server.
fn safe_id(id: &str) -> String {
    let safe: String = id.chars().map(|c| if c.is_control() || "/\\:".contains(c) { '_' } else { c }).collect();
    if safe.starts_with('.') {
        format!("_{safe}")
    } else {
        safe
    }
}

/// A list in which more sources are looked for when the reader refreshes them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceList {
    #[serde(default)]
    pub caption: String,
    pub format: ListFormat,
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ListFormat {
    /// CrossWire's `masterRepoList.conf`.
    SwordMasterList,
    /// A JSON file of the form of `Configuration`, whose sources are taken (its own lists are not followed).
    Sources,
}

impl SourceList {
    /// The sources in the list's bytes.
    pub(crate) fn read(&self, bytes: &[u8]) -> Result<Vec<Source>, String> {
        match self.format {
            ListFormat::SwordMasterList => {
                let found = read_master_list(bytes);
                if found.is_empty() {
                    return Err("the list names no repository".into());
                }
                Ok(found)
            }
            ListFormat::Sources => Ok(Configuration::parse(bytes)?.sources),
        }
    }
}

/// What the app ships: the sources a reader starts with, and the lists in which more are looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Configuration {
    pub source_lists: Vec<SourceList>,
    pub sources: Vec<Source>,
}

impl Configuration {
    /// `{"version": 1, "sourceLists": [...], "sources": [...]}`. A source or list of a format this version does not know,
    /// without what it needs, or of an id or caption used before, is left out; a file that is not JSON, or of another version, is an error.
    pub fn parse(json: &[u8]) -> Result<Configuration, String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct File {
            version: i64,
            #[serde(default)]
            source_lists: Vec<Value>,
            #[serde(default)]
            sources: Vec<Value>,
        }
        let file: File = serde_json::from_slice(json).map_err(|e| e.to_string())?;
        if file.version != VERSION {
            return Err(format!("version {} of the sources' form, not {VERSION}", file.version));
        }
        let mut sources: Vec<Source> = Vec::new();
        for value in file.sources {
            let Ok(mut source) = serde_json::from_value::<Source>(value) else { continue };
            source.id = safe_id(&source.id);
            if source.problem().is_none()
                && !source.id.is_empty()
                && !sources.iter().any(|s| s.id == source.id || s.caption == source.caption)
            {
                sources.push(source);
            }
        }
        let source_lists = file
            .source_lists
            .into_iter()
            .filter_map(|value| serde_json::from_value::<SourceList>(value).ok())
            .filter(|list| is_web(&list.url))
            .collect();
        Ok(Configuration { source_lists, sources })
    }
}

impl Default for Configuration {
    /// The library's own, `sources.json`.
    fn default() -> Configuration {
        Configuration::parse(include_bytes!("../sources.json"))
            .expect("the library's sources.json is read by its tests")
    }
}

/// The reader's sources, in their file's order.
#[derive(Debug, Clone)]
pub struct Sources {
    file: PathBuf,
    sources: Vec<Source>,
}

const FILE: &str = "sources.json";
/// SWORD's file, which versions before 0.6.0 kept the SWORD sources in.
const OLD_FILE: &str = "InstallMgr.conf";

impl Sources {
    /// The sources kept in `folder`. With none kept, the configuration's are, or those of an older version's
    /// `InstallMgr.conf` (left as it is) and the configuration's USFM sources, which that version had apart. A file that
    /// cannot be read is put aside (`sources.json.unreadable`) and the configuration's sources taken.
    pub fn open(folder: &Path, configuration: &Configuration) -> io::Result<Sources> {
        let file = folder.join(FILE);
        match std::fs::read(&file) {
            Ok(bytes) => match Configuration::parse(&bytes) {
                Ok(kept) => return Ok(Sources { file, sources: kept.sources }),
                Err(_) => std::fs::rename(&file, folder.join("sources.json.unreadable"))?,
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if let Ok(bytes) = std::fs::read(folder.join(OLD_FILE)) {
                    let mut sources = Sources { file, sources: read_install_mgr(&bytes) };
                    for source in configuration.sources.iter().filter(|s| !s.is_sword()) {
                        sources.take(source.clone());
                    }
                    sources.save()?;
                    return Ok(sources);
                }
            }
            Err(e) => return Err(e),
        }
        Sources::reset(folder, configuration)
    }

    /// The configuration's sources alone, written afresh.
    pub fn reset(folder: &Path, configuration: &Configuration) -> io::Result<Sources> {
        let sources = Sources { file: folder.join(FILE), sources: configuration.sources.clone() };
        sources.save()?;
        Ok(sources)
    }

    pub fn list(&self) -> &[Source] {
        &self.sources
    }

    pub fn get(&self, caption: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.caption == caption)
    }

    /// The folder the sources file is in, where each source's list of modules is kept.
    pub fn folder(&self) -> &Path {
        self.file.parent().unwrap_or(Path::new("."))
    }

    /// Adds a source; false (and nothing changes) when one of that caption is there. Its id is made from the caption when it has none,
    /// and made another when it is taken. One without what its format needs is refused (`InvalidInput`).
    pub fn add(&mut self, mut source: Source) -> io::Result<bool> {
        if let Some(problem) = source.problem() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, problem));
        }
        if self.get(&source.caption).is_some() {
            return Ok(false);
        }
        source.id = free_id(&self.sources, if source.id.is_empty() { &source.caption } else { &source.id });
        self.sources.push(source);
        self.save()?;
        Ok(true)
    }

    /// Removes the source of that caption, and what was kept of it; false when there is none.
    pub fn remove(&mut self, caption: &str) -> io::Result<bool> {
        let Some(at) = self.sources.iter().position(|s| s.caption == caption) else { return Ok(false) };
        let removed = self.sources.remove(at);
        self.save()?;
        if removed.is_sword() {
            let _ = std::fs::remove_dir_all(self.folder().join(&removed.id));
        } else {
            let _ = std::fs::remove_file(self.catalogue_file(&removed));
        }
        Ok(true)
    }

    /// Where a USFM source's catalogue is kept.
    pub(crate) fn catalogue_file(&self, source: &Source) -> PathBuf {
        let safe: String =
            source.id.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect();
        self.folder().join(format!("catalogue-{safe}.csv"))
    }

    /// Brings in what the configuration and the lists name: each source not yet there (by id, caption or place) is added
    /// once, and one the configuration has under the same id takes its address, so that a moved server is followed. A
    /// source of a list that cannot be fetched from (FTP) is left out. The captions added.
    pub fn merge(&mut self, configuration: &Configuration, found: Vec<Source>) -> io::Result<Vec<String>> {
        let before = self.sources.clone();
        let mut added = Vec::new();
        for source in &configuration.sources {
            if let Some(mine) = self.sources.iter_mut().find(|s| s.id == source.id) {
                mine.offers = source.offers.clone();
            } else if self.take(source.clone()) {
                added.push(source.caption.clone());
            }
        }
        for source in found.into_iter().filter(Source::usable) {
            let caption = source.caption.clone();
            if self.take(source) {
                added.push(caption);
            }
        }
        if self.sources != before {
            self.save()?;
        }
        Ok(added)
    }

    /// Adds a source unless it is there already; does not save.
    fn take(&mut self, source: Source) -> bool {
        let there = |s: &Source| s.id == source.id || s.caption == source.caption || s.place() == source.place();
        if source.problem().is_some() || self.sources.iter().any(there) {
            return false;
        }
        self.sources.push(source);
        true
    }

    fn save(&self) -> io::Result<()> {
        let text = serde_json::to_string_pretty(&json!({ "version": VERSION, "sources": self.sources }))?;
        std::fs::create_dir_all(self.folder())?;
        let temporary = self.file.with_extension("json.new");
        std::fs::write(&temporary, text + "\n")?;
        std::fs::rename(&temporary, &self.file)
    }
}

/// `wanted`, or with a number after it when one of `sources` has it.
fn free_id(sources: &[Source], wanted: &str) -> String {
    let stem = safe_id(wanted);
    let taken = |id: &str| sources.iter().any(|s| s.id == id);
    let mut id = stem.clone();
    let mut n = 1;
    while taken(&id) {
        n += 1;
        id = format!("{stem}-{n}");
    }
    id
}

// ---- SWORD's forms

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Protocol {
    Https,
    Http,
    Ftp,
}

impl Protocol {
    /// A conf type ("HTTPSSource", "HTTPSPackagePreference"): the protocol, and whether it is a package entry.
    fn of_type(key: &str) -> Option<(Protocol, bool)> {
        Some(match key {
            "HTTPSSource" => (Protocol::Https, false),
            "HTTPSPackagePreference" => (Protocol::Https, true),
            "HTTPSource" => (Protocol::Http, false),
            "HTTPPackagePreference" => (Protocol::Http, true),
            "FTPSource" => (Protocol::Ftp, false),
            "FTPPackagePreference" => (Protocol::Ftp, true),
            _ => return None,
        })
    }

    fn url(self, host: &str, directory: &str) -> String {
        let scheme = match self {
            Protocol::Https => "https",
            Protocol::Http => "http",
            Protocol::Ftp => "ftp",
        };
        match directory.trim_matches('/') {
            "" => format!("{scheme}://{host}/"),
            directory => format!("{scheme}://{host}/{directory}/"),
        }
    }
}

/// "caption|host|directory|||uid" (fewer fields are allowed, as SWORD allows them).
fn fields(value: &str) -> Option<(String, String, String, String)> {
    let f: Vec<&str> = value.split('|').collect();
    if f.len() < 3 || f[0].is_empty() || f[1].is_empty() {
        return None;
    }
    let uid = if f.len() > 5 { f[f.len() - 1] } else { "" };
    Some((f[0].into(), f[1].into(), f[2].into(), uid.into()))
}

/// The sources of an `InstallMgr.conf`, as SWORD, SwordKit and eBiblia before 0.6.0 wrote it.
fn read_install_mgr(bytes: &[u8]) -> Vec<Source> {
    struct Entry {
        protocol: Protocol,
        caption: String,
        host: String,
        directory: String,
        uid: String,
    }
    let mut kept: Vec<Entry> = Vec::new();
    let mut packages: Vec<Entry> = Vec::new();
    for section in Conf::sections(bytes).iter().filter(|s| s.name == "Sources") {
        for e in section.entries() {
            let (Some((protocol, package)), Some((caption, host, directory, uid))) =
                (Protocol::of_type(&e.key), fields(&e.value))
            else {
                continue;
            };
            let entry = Entry { protocol, caption, host, directory, uid };
            if package {
                packages.push(entry);
            } else if !kept.iter().any(|s| s.caption == entry.caption) {
                kept.push(entry);
            }
        }
    }
    // a package entry whose source is FTP (as SWORD's sync leaves CrossWire's repositories) or missing makes it a source
    // over HTTP(S)
    for mut entry in packages.into_iter().filter(|p| p.protocol != Protocol::Ftp) {
        entry.uid = entry.uid.strip_suffix("-pkg").unwrap_or(&entry.uid).to_string();
        match kept.iter_mut().find(|s| s.caption == entry.caption) {
            Some(s) if s.protocol != Protocol::Ftp => {}
            Some(s) => *s = entry,
            None => kept.push(entry),
        }
    }
    // each source's list of modules is kept in a folder named by its uid: one given twice (SwordKit's defaults gave
    // CrossWire Beta's to IBT) or not at all gets one of its own
    let mut sources: Vec<Source> = Vec::new();
    for s in kept {
        let uid = if s.uid.is_empty() { format!("{}-{}", s.host, s.caption) } else { s.uid };
        let source = Source::sword(&free_id(&sources, &uid), &s.caption, &s.protocol.url(&s.host, &s.directory));
        if source.problem().is_none() {
            sources.push(source);
        }
    }
    sources
}

/// The repositories of CrossWire's master list, each once, over HTTPS where the list offers it, else HTTP, else FTP.
fn read_master_list(bytes: &[u8]) -> Vec<Source> {
    let mut offered: Vec<(Protocol, Source)> = Vec::new();
    for section in Conf::sections(bytes).into_iter().filter(|s| s.name == "Repos") {
        for e in section.entries().iter().filter(|e| !e.key.trim_start().starts_with('#')) {
            let Some((kind, rest)) = e.value.split_once('=') else { continue };
            let (Some((protocol, _)), Some((caption, host, directory, _))) = (Protocol::of_type(kind), fields(rest))
            else {
                continue;
            };
            let source = Source::sword(&safe_id(e.key.trim()), &caption, &protocol.url(&host, &directory));
            match offered.iter_mut().find(|(_, o)| o.caption == source.caption) {
                Some(o) if protocol < o.0 => *o = (protocol, source),
                Some(_) => {}
                None => offered.push((protocol, source)),
            }
        }
    }
    offered.into_iter().map(|(_, source)| source).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ebiblia-fetch-sources-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn captions(sources: &Sources) -> Vec<&str> {
        sources.list().iter().map(|s| s.caption.as_str()).collect()
    }

    #[test]
    fn the_librarys_own_file_is_read_whole() {
        let ours = Configuration::default();
        let file: Value = serde_json::from_slice(include_bytes!("../sources.json")).unwrap();
        assert_eq!(json!(ours.sources), file["sources"], "no source left out, and each as written");
        assert_eq!(json!(ours.source_lists), file["sourceLists"]);
        let crosswire = &ours.sources[0];
        assert_eq!(
            crosswire.url("packages/KJV.zip").unwrap(),
            "https://crosswire.org/ftpmirror/pub/sword/raw/packages/KJV.zip"
        );
        let ebible = ours.sources.iter().find(|s| s.id == "ebible-usfm").unwrap();
        assert_eq!(ebible.download_url("eng-kjv2006").unwrap(), "https://ebible.org/Scriptures/eng-kjv2006_usfm.zip");
        assert_eq!(ebible.details_url("x").unwrap(), "https://ebible.org/Scriptures/details.php?id=x");
        assert_eq!((ebible.url("mods.d.tar.gz"), crosswire.download_url("x")), (None, None));
    }

    #[test]
    fn what_cannot_be_used_is_left_out() {
        let read = Configuration::parse(
            br#"{"version": 1, "sourceLists": [
                {"format": "rss", "url": "https://example.org/a"}, {"format": "sources", "url": "ftp://example.org/b"},
                {"format": "sources", "url": "https://example.org/more.json"}],
              "sources": [
                {"id": "../../x", "caption": "Up", "format": "sword", "url": "https://example.org/up"},
                {"id": "a", "caption": "Two\nInstallSize=1", "format": "sword", "url": "https://example.org/"},
                {"id": "b", "caption": "No address", "format": "sword"},
                {"id": "c", "caption": "Another form", "format": "osis", "url": "https://example.org/"},
                {"id": "d", "caption": "No id in it", "format": "usfm", "catalogue": "https://e.org/c", "download": "https://e.org/d"},
                {"id": "e", "caption": "Up", "format": "sword", "url": "https://example.org/again"}]}"#,
        )
        .unwrap();
        assert_eq!(
            read.sources,
            [Source::sword("_.._.._x", "Up", "https://example.org/up")],
            "no way out of the folder"
        );
        assert_eq!(read.source_lists.len(), 1);
        assert!(Configuration::parse(br#"{"version": 2, "sources": []}"#).is_err());
        assert!(Configuration::parse(b"<html>").is_err());
    }

    #[test]
    fn the_configuration_is_kept_and_read_back() {
        let dir = temp("defaults");
        let configuration = Configuration::default();
        let written = Sources::open(&dir, &configuration).unwrap();
        assert_eq!(written.list(), configuration.sources);
        let none = Configuration { source_lists: vec![], sources: vec![] };
        assert_eq!(Sources::open(&dir, &none).unwrap().list(), configuration.sources, "from its file");
        std::fs::write(dir.join(FILE), "{ broken").unwrap();
        assert_eq!(Sources::open(&dir, &configuration).unwrap().list(), configuration.sources);
        assert_eq!(std::fs::read(dir.join("sources.json.unreadable")).unwrap(), b"{ broken", "put aside, not lost");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_older_versions_sources_carry_over() {
        // SwordKit's file after SWORD's sync (shortened): FTP sources with orphan HTTPS package entries
        let dir = temp("synced");
        let old = "\n[General]\nPassiveFTP=true\nCAInfo=\n\n[Sources]\n\
             HTTPSPackagePreference=CrossWire|crosswire.org|/ftpmirror/pub/sword/raw|||20220529224400-pkg\n\
             HTTPSPackagePreference=CrossWire (https)|crosswire.org|/ftpmirror/pub/sword/raw/|||20081216195755-pkg\n\
             HTTPSSource=CrossWire (https)|crosswire.org|/ftpmirror/pub/sword/raw/|||20081216195755\n\
             HTTPSSource=Mine|example.org|/sword|||example.org-Mine\n\
             HTTPSSource=Beta|example.org|/beta|||20120224005000\n\
             HTTPSSource=Twice|example.org|/twice|||20120224005000\n\
             HTTPSSource=None|example.org||||\n\
             FTPSource=CrossWire|ftp.crosswire.org|/pub/sword/raw|||20081216195754\n\
             FTPSource=IBT|ftp.ibt.org.ru|/pub/modsword/raw|||20120224005200\n";
        std::fs::write(dir.join(OLD_FILE), old).unwrap();
        let sources = Sources::open(&dir, &Configuration::default()).unwrap();
        let mut expected = vec![
            Source::sword("20081216195755", "CrossWire (https)", "https://crosswire.org/ftpmirror/pub/sword/raw/"),
            Source::sword("example.org-Mine", "Mine", "https://example.org/sword/"),
            Source::sword("20120224005000", "Beta", "https://example.org/beta/"),
            Source::sword("20120224005000-2", "Twice", "https://example.org/twice/"),
            Source::sword("example.org-None", "None", "https://example.org/"),
            Source::sword("20220529224400", "CrossWire", "https://crosswire.org/ftpmirror/pub/sword/raw/"),
            Source::sword("20120224005200", "IBT", "ftp://ftp.ibt.org.ru/pub/modsword/raw/"),
        ];
        assert!(!expected[6].usable() && expected[6].url("mods.d.tar.gz").is_none());
        expected.push(Configuration::default().sources.pop().unwrap()); // eBible.org's Bibles, which the apps had apart
        assert_eq!(sources.list(), expected);
        // from then on the new file is the one read
        std::fs::write(dir.join(OLD_FILE), "[Sources]\n").unwrap();
        assert_eq!(Sources::open(&dir, &Configuration::default()).unwrap().list(), expected);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// CrossWire's list of 2026-12-02 (shortened).
    const MASTER: &str = "[Repos]\n\
        20220529224400=HTTPSPackagePreference=CrossWire|crosswire.org|/ftpmirror/pub/sword/raw\n\
        20081216195754=FTPSource=CrossWire|ftp.crosswire.org|/pub/sword/raw\n\
        #20090514005700=FTPSource=Bible.org|ftp.bible.org|/sword\n\
        20260902023000=HTTPSPackagePreference=Bible.org|crosswire.org|/ftpmirror/pub/bible.org/sword\n\
        20090514005700=FTPSource=Bible.org|ftp.crosswire.org|/pub/bible.org/sword\n\
        20260902040300=HTTPPackagePreference=Xiphos|ftp.xiphos.org|/pub/xiphos\n\
        20090514005900=FTPSource=Xiphos|ftp.xiphos.org|/pub/xiphos\n\
        20120224005200=FTPSource=IBT|ftp.ibt.org.ru|/pub/modsword/raw\n\
        20260902021100=HTTPSPackagePreference=eBible.org|ebible.org|/sword\n";

    #[test]
    fn a_master_list_adds_each_repository_once_over_https() {
        let dir = temp("master");
        let configuration = Configuration::default();
        let mut sources = Sources::open(&dir, &configuration).unwrap();
        let found = || configuration.source_lists[0].read(MASTER.as_bytes()).unwrap();
        assert_eq!(sources.merge(&configuration, found()).unwrap(), vec!["Bible.org", "Xiphos"]);
        assert_eq!(
            sources.get("Bible.org").unwrap(),
            &Source::sword("20260902023000", "Bible.org", "https://crosswire.org/ftpmirror/pub/bible.org/sword/")
        );
        assert_eq!(sources.get("Xiphos").unwrap().url("x").unwrap(), "http://ftp.xiphos.org/pub/xiphos/x");
        assert!(sources.merge(&configuration, found()).unwrap().is_empty(), "a second merge adds nothing");
        assert_eq!(Sources::open(&dir, &configuration).unwrap().list(), sources.list(), "as it was written");
        assert!(configuration.source_lists[0].read(b"<html>not found</html>").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_configuration_adds_its_sources_and_moves_those_it_had() {
        let dir = temp("moved");
        let old = Configuration {
            source_lists: vec![],
            sources: vec![Source::sword("one", "One", "https://old.example/sword/")],
        };
        let mut sources = Sources::open(&dir, &old).unwrap();
        sources.add(Source::sword("", "Mine", "https://mine.example/")).unwrap();
        let new = Configuration {
            source_lists: vec![],
            sources: vec![
                Source::sword("one", "One", "https://new.example/sword/"),
                Source::sword("two", "Two", "https://two.example/"),
                Source::sword("three", "Three", "http://MINE.example"),
            ],
        };
        assert_eq!(sources.merge(&new, vec![]).unwrap(), ["Two"]);
        assert_eq!(captions(&sources), ["One", "Mine", "Two"], "Three is Mine's place");
        assert_eq!(sources.list()[0].url("x").unwrap(), "https://new.example/sword/x");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn adding_and_removing() {
        let dir = temp("edit");
        let configuration = Configuration::default();
        let mut sources = Sources::open(&dir, &configuration).unwrap();
        let mine = Source::sword("", "Mine", "https://example.org/sword");
        assert!(sources.add(mine.clone()).unwrap());
        assert!(!sources.add(mine).unwrap(), "a caption once");
        assert!(sources.add(Source::sword("Mine", "Other", "https://example.org/other")).unwrap());
        assert_eq!(sources.get("Other").unwrap().id, "Mine-2", "an id of its own");
        let bad = sources.add(Source::sword("", "Bad", "example.org")).unwrap_err();
        assert_eq!(bad.kind(), io::ErrorKind::InvalidInput);
        std::fs::create_dir_all(dir.join("Mine/mods.d")).unwrap();
        assert!(sources.remove("Mine").unwrap());
        assert!(!dir.join("Mine").exists(), "its list goes with it");
        assert!(!sources.remove("Mine").unwrap());
        let usfm = Source { id: "u".into(), caption: "Bibles".into(), ..configuration.sources[5].clone() };
        assert!(sources.add(usfm.clone()).unwrap(), "a source of USFM Bibles, as one of SWORD modules");
        assert_eq!(Sources::open(&dir, &configuration).unwrap().get("Bibles"), Some(&usfm));
        std::fs::write(dir.join("catalogue-u.csv"), "x").unwrap();
        assert!(sources.remove("Bibles").unwrap() && !dir.join("catalogue-u.csv").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
