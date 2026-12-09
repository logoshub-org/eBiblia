// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! The sources of modules: SWORD's `InstallMgr.conf` (`docs/SWORD-FORMAT.md` §10), read as SWORD and SwordKit wrote it so
//! the sources a reader added carry over, and written in the same form; CrossWire's master list of repositories merged
//! into it.

use std::io;
use std::path::{Path, PathBuf};

use ebmodules::Conf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Https,
    Http,
    /// Not fetched: the platforms' HTTP has no FTP (the apps show such a source as unusable).
    Ftp,
}

impl Protocol {
    /// "HTTPS", "HTTP", "FTP", as SwordKit named them.
    pub fn name(self) -> &'static str {
        match self {
            Protocol::Https => "HTTPS",
            Protocol::Http => "HTTP",
            Protocol::Ftp => "FTP",
        }
    }

    pub fn parse(name: &str) -> Option<Protocol> {
        match name.to_ascii_uppercase().as_str() {
            "HTTPS" => Some(Protocol::Https),
            "HTTP" => Some(Protocol::Http),
            "FTP" => Some(Protocol::Ftp),
            _ => None,
        }
    }

    /// The conf's types: the source's ("HTTPSSource") and its package entry's ("HTTPSPackagePreference").
    fn types(self) -> (&'static str, &'static str) {
        match self {
            Protocol::Https => ("HTTPSSource", "HTTPSPackagePreference"),
            Protocol::Http => ("HTTPSource", "HTTPPackagePreference"),
            Protocol::Ftp => ("FTPSource", "FTPPackagePreference"),
        }
    }

    /// A conf type: the protocol, and whether it is a package entry.
    fn of_type(key: &str) -> Option<(Protocol, bool)> {
        [Protocol::Https, Protocol::Http, Protocol::Ftp].into_iter().find_map(|p| {
            let (source, package) = p.types();
            (key == source).then_some((p, false)).or((key == package).then_some((p, true)))
        })
    }
}

/// A source of modules: a repository on a web server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub caption: String,
    pub protocol: Protocol,
    pub host: String,
    /// The repository's folder on the host ("/ftpmirror/pub/sword/raw/").
    pub directory: String,
    /// Names the folder its list of modules is kept in, beside the sources file.
    pub uid: String,
    /// The source offers its modules as `packages/<Module>.zip`. (SWORD 1.9 asks every HTTP source for a package first
    /// in any case, and so does eBiblia; kept so the file reads back as written.)
    pub package_preference: bool,
}

impl Source {
    /// The URL of `path` in the repository (`mods.d.tar.gz`, `packages/KJV.zip`); None for an FTP source.
    pub fn url(&self, path: &str) -> Option<String> {
        let scheme = match self.protocol {
            Protocol::Https => "https",
            Protocol::Http => "http",
            Protocol::Ftp => return None,
        };
        let directory = self.directory.trim_matches('/');
        let directory = if directory.is_empty() { String::new() } else { format!("/{directory}") };
        Some(format!("{scheme}://{}{directory}/{}", self.host, path.trim_start_matches('/')))
    }

    fn same_place(&self, other: &Source) -> bool {
        self.host.eq_ignore_ascii_case(&other.host)
            && self.directory.trim_matches('/') == other.directory.trim_matches('/')
    }

    fn line(&self, package: bool) -> String {
        let (source, package_type) = self.protocol.types();
        let key = if package { package_type } else { source };
        let uid = if package { format!("{}-pkg", self.uid) } else { self.uid.clone() };
        format!("{key}={}|{}|{}|||{uid}\n", self.caption, self.host, self.directory)
    }
}

/// The five sources SwordKit 0.2.0 wrote when there was no sources file (`swx_install_new`).
pub fn default_sources() -> Vec<Source> {
    let https = |caption: &str, host: &str, directory: &str, uid: &str, package: bool| Source {
        caption: caption.into(),
        protocol: Protocol::Https,
        host: host.into(),
        directory: directory.into(),
        uid: uid.into(),
        package_preference: package,
    };
    vec![
        https("CrossWire (https)", "crosswire.org", "/ftpmirror/pub/sword/raw/", "20081216195755", true),
        https("eBible.org (https)", "eBible.org", "/sword/", "20190314213800", true),
        https("CrossWire Beta (https)", "crosswire.org", "/ftpmirror/pub/sword/betaraw/", "20120224005000", true),
        https(
            "Deutsche Bibelgesellschaft (https)",
            "crosswire.org",
            "/ftpmirror/pub/sword/dbgraw/",
            "20120224005001",
            true,
        ),
        // SwordKit gave IBT CrossWire Beta's uid; read back, the file gives it one of its own (`Sources::open`)
        https("IBT (https)", "ibt.org.ru", "/pub/modsword/raw", "20120224005000-2", false),
    ]
}

/// The URL of CrossWire's master list of repositories.
pub const MASTER_LIST_URL: &str = "https://crosswire.org/ftpmirror/pub/sword/masterRepoList.conf";

/// The sources file and its sources, in the file's order.
#[derive(Debug, Clone)]
pub struct Sources {
    file: PathBuf,
    general: Vec<(String, String)>,
    sources: Vec<Source>,
}

/// "caption|host|directory|||uid" (fewer fields are allowed, as SWORD allows them).
fn fields(value: &str) -> Option<(String, String, String, String)> {
    let f: Vec<&str> = value.split('|').collect();
    if f.len() < 3 || f[0].is_empty() {
        return None;
    }
    let uid = if f.len() > 5 { f[f.len() - 1] } else { "" };
    Some((f[0].into(), f[1].into(), f[2].into(), uid.into()))
}

impl Sources {
    /// The sources file in `folder` (`InstallMgr.conf`), written with the default sources when there is none.
    pub fn open(folder: &Path) -> io::Result<Sources> {
        let file = folder.join("InstallMgr.conf");
        if !file.exists() {
            return Sources::reset(folder);
        }
        let bytes = std::fs::read(&file)?;
        let mut general = Vec::new();
        let mut sources: Vec<Source> = Vec::new();
        let mut packages: Vec<(Protocol, String, String, String, String)> = Vec::new();
        for section in Conf::sections(&bytes) {
            match section.name.as_str() {
                "General" => {
                    general.extend(section.entries().iter().map(|e| (e.key.clone(), e.value.clone())));
                }
                "Sources" => {
                    for e in section.entries() {
                        let (Some((protocol, package)), Some((caption, host, directory, uid))) =
                            (Protocol::of_type(&e.key), fields(&e.value))
                        else {
                            continue;
                        };
                        if package {
                            packages.push((protocol, caption, host, directory, uid));
                        } else if !sources.iter().any(|s| s.caption == caption) {
                            sources.push(Source { caption, protocol, host, directory, uid, package_preference: false });
                        }
                    }
                }
                _ => {}
            }
        }
        // a package entry marks its source; one whose source is FTP (as SWORD's sync leaves CrossWire's repositories)
        // or missing makes it a source over HTTP(S)
        for (protocol, caption, host, directory, uid) in packages {
            if protocol == Protocol::Ftp {
                continue;
            }
            let uid = uid.strip_suffix("-pkg").unwrap_or(&uid).to_string();
            match sources.iter_mut().find(|s| s.caption == caption) {
                Some(s) if s.protocol != Protocol::Ftp => s.package_preference = true,
                Some(s) => *s = Source { caption, protocol, host, directory, uid, package_preference: true },
                None => sources.push(Source { caption, protocol, host, directory, uid, package_preference: true }),
            }
        }
        // each source's list of modules is kept in a folder named by its uid: one given twice (SwordKit's defaults gave
        // CrossWire Beta's to IBT) or not at all gets one of its own
        let mut changed = false;
        for i in 0..sources.len() {
            let taken = |uid: &str, sources: &[Source]| uid.is_empty() || sources[..i].iter().any(|s| s.uid == uid);
            if taken(&sources[i].uid, &sources) {
                let stem = if sources[i].uid.is_empty() {
                    format!("{}-{}", sources[i].host, sources[i].caption)
                } else {
                    sources[i].uid.clone()
                };
                let stem: String = stem
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || ".-_".contains(c) { c } else { '_' })
                    .collect();
                let mut n = 1;
                let mut uid = stem.clone();
                while taken(&uid, &sources) {
                    n += 1;
                    uid = format!("{stem}-{n}");
                }
                sources[i].uid = uid;
                changed = true;
            }
        }
        let sources = Sources { file, general, sources };
        if changed {
            sources.save()?;
        }
        Ok(sources)
    }

    /// The default sources alone, written afresh.
    pub fn reset(folder: &Path) -> io::Result<Sources> {
        let sources = Sources {
            file: folder.join("InstallMgr.conf"),
            general: vec![("PassiveFTP".into(), "true".into())],
            sources: default_sources(),
        };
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

    /// Adds a source; false (and nothing changes) when one of that caption is there.
    pub fn add(&mut self, source: Source) -> io::Result<bool> {
        if self.get(&source.caption).is_some() || source.caption.contains('|') {
            return Ok(false);
        }
        self.sources.push(source);
        self.save()?;
        Ok(true)
    }

    /// Removes the source of that caption, and its list of modules; false when there is none.
    pub fn remove(&mut self, caption: &str) -> io::Result<bool> {
        let Some(at) = self.sources.iter().position(|s| s.caption == caption) else { return Ok(false) };
        let removed = self.sources.remove(at);
        self.save()?;
        if !removed.uid.is_empty() && !self.sources.iter().any(|s| s.uid == removed.uid) {
            let _ = std::fs::remove_dir_all(self.folder().join(&removed.uid));
        }
        Ok(true)
    }

    /// Merges CrossWire's master list of repositories (`MASTER_LIST_URL`'s bytes): each repository not already a
    /// source (by caption, or by host and folder) is added once, over HTTPS where the list offers it, else HTTP; one the
    /// list offers only by FTP is left out. (SWORD's sync adds every entry, so its repositories became FTP sources the
    /// apps cannot use: `docs/SWORD-FORMAT.md` §10.) The captions added.
    pub fn merge_master_list(&mut self, bytes: &[u8]) -> io::Result<Vec<String>> {
        let mut offered: Vec<Source> = Vec::new();
        for section in Conf::sections(bytes).into_iter().filter(|s| s.name == "Repos") {
            for e in section.entries() {
                if e.key.trim_start().starts_with('#') {
                    continue;
                }
                let Some((kind, rest)) = e.value.split_once('=') else { continue };
                let (Some((protocol, package)), Some((caption, host, directory, _))) =
                    (Protocol::of_type(kind), fields(&format!("{rest}|||")))
                else {
                    continue;
                };
                let candidate = Source {
                    caption,
                    protocol,
                    host,
                    directory,
                    uid: e.key.trim().into(),
                    package_preference: package,
                };
                let rank = |p: Protocol| match p {
                    Protocol::Https => 0,
                    Protocol::Http => 1,
                    Protocol::Ftp => 2,
                };
                match offered.iter_mut().find(|o| o.caption == candidate.caption) {
                    Some(o) if rank(candidate.protocol) < rank(o.protocol) => *o = candidate,
                    Some(_) => {}
                    None => offered.push(candidate),
                }
            }
        }
        let mut added = Vec::new();
        for source in offered {
            if source.protocol == Protocol::Ftp
                || self.sources.iter().any(|s| s.caption == source.caption || s.same_place(&source))
            {
                continue;
            }
            added.push(source.caption.clone());
            self.sources.push(source);
        }
        if !added.is_empty() {
            self.save()?;
        }
        Ok(added)
    }

    fn save(&self) -> io::Result<()> {
        let mut text = String::from("[General]\n");
        for (key, value) in &self.general {
            text.push_str(&format!("{key}={value}\n"));
        }
        text.push_str("\n[Sources]\n");
        for source in &self.sources {
            text.push_str(&source.line(false));
            if source.package_preference && source.protocol != Protocol::Ftp {
                text.push_str(&source.line(true));
            }
        }
        if let Some(folder) = self.file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let temporary = self.file.with_extension("conf.new");
        std::fs::write(&temporary, text)?;
        std::fs::rename(&temporary, &self.file)
    }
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

    #[test]
    fn urls() {
        let s = &default_sources()[0];
        assert_eq!(s.url("mods.d.tar.gz").unwrap(), "https://crosswire.org/ftpmirror/pub/sword/raw/mods.d.tar.gz");
        assert_eq!(
            s.url("packages/KJV.zip").unwrap(),
            "https://crosswire.org/ftpmirror/pub/sword/raw/packages/KJV.zip"
        );
        let ibt = &default_sources()[4];
        assert_eq!(ibt.url("mods.d.tar.gz").unwrap(), "https://ibt.org.ru/pub/modsword/raw/mods.d.tar.gz");
    }

    #[test]
    fn defaults_written_and_read_back() {
        let dir = temp("defaults");
        let written = Sources::open(&dir).unwrap();
        assert_eq!(written.list(), default_sources().as_slice());
        assert_eq!(Sources::open(&dir).unwrap().list(), default_sources().as_slice());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_what_swordkit_wrote_after_a_sync() {
        // SwordKit's file after SWORD's sync (shortened): FTP sources with orphan HTTPS package entries
        let dir = temp("synced");
        std::fs::write(
            dir.join("InstallMgr.conf"),
            "\n[General]\nPassiveFTP=true\nCAInfo=\n\n[Sources]\n\
             HTTPSPackagePreference=CrossWire|crosswire.org|/ftpmirror/pub/sword/raw|||20220529224400-pkg\n\
             HTTPSPackagePreference=CrossWire (https)|crosswire.org|/ftpmirror/pub/sword/raw/|||20081216195755-pkg\n\
             HTTPSSource=CrossWire (https)|crosswire.org|/ftpmirror/pub/sword/raw/|||20081216195755\n\
             HTTPSSource=Mine|example.org|/sword|||example.org-Mine\n\
             FTPSource=CrossWire|ftp.crosswire.org|/pub/sword/raw|||20081216195754\n\
             FTPSource=IBT|ftp.ibt.org.ru|/pub/modsword/raw|||20120224005200\n",
        )
        .unwrap();
        let sources = Sources::open(&dir).unwrap();
        let list: Vec<(&str, Protocol, &str, &str, bool)> = sources
            .list()
            .iter()
            .map(|s| (s.caption.as_str(), s.protocol, s.host.as_str(), s.uid.as_str(), s.package_preference))
            .collect();
        assert_eq!(
            list,
            vec![
                ("CrossWire (https)", Protocol::Https, "crosswire.org", "20081216195755", true),
                ("Mine", Protocol::Https, "example.org", "example.org-Mine", false),
                ("CrossWire", Protocol::Https, "crosswire.org", "20220529224400", true),
                ("IBT", Protocol::Ftp, "ftp.ibt.org.ru", "20120224005200", false),
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn master_list_adds_each_repository_once_over_https() {
        let dir = temp("master");
        let mut sources = Sources::open(&dir).unwrap();
        // CrossWire's list of 2026-12-02 (shortened)
        let master = "[Repos]\n\
            20220529224400=HTTPSPackagePreference=CrossWire|crosswire.org|/ftpmirror/pub/sword/raw\n\
            20081216195754=FTPSource=CrossWire|ftp.crosswire.org|/pub/sword/raw\n\
            #20090514005700=FTPSource=Bible.org|ftp.bible.org|/sword\n\
            20260902023000=HTTPSPackagePreference=Bible.org|crosswire.org|/ftpmirror/pub/bible.org/sword\n\
            20090514005700=FTPSource=Bible.org|ftp.crosswire.org|/pub/bible.org/sword\n\
            20260902040300=HTTPPackagePreference=Xiphos|ftp.xiphos.org|/pub/xiphos\n\
            20090514005900=FTPSource=Xiphos|ftp.xiphos.org|/pub/xiphos\n\
            20120224005200=FTPSource=IBT|ftp.ibt.org.ru|/pub/modsword/raw\n\
            20260902021100=HTTPSPackagePreference=eBible.org|ebible.org|/sword\n";
        let added = sources.merge_master_list(master.as_bytes()).unwrap();
        assert_eq!(added, vec!["Bible.org", "Xiphos"]);
        let bible = sources.get("Bible.org").unwrap();
        assert_eq!(
            (bible.protocol, bible.uid.as_str(), bible.package_preference),
            (Protocol::Https, "20260902023000", true)
        );
        assert_eq!(sources.get("Xiphos").unwrap().protocol, Protocol::Http);
        assert!(sources.merge_master_list(master.as_bytes()).unwrap().is_empty(), "a second merge adds nothing");
        assert_eq!(Sources::open(&dir).unwrap().list(), sources.list(), "the file reads back as it was written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn adding_and_removing() {
        let dir = temp("edit");
        let mut sources = Sources::open(&dir).unwrap();
        let mine = Source {
            caption: "Mine".into(),
            protocol: Protocol::Https,
            host: "example.org".into(),
            directory: "/sword".into(),
            uid: "example.org-Mine".into(),
            package_preference: false,
        };
        assert!(sources.add(mine.clone()).unwrap());
        assert!(!sources.add(mine.clone()).unwrap(), "a caption once");
        std::fs::create_dir_all(dir.join("example.org-Mine/mods.d")).unwrap();
        assert!(sources.remove("Mine").unwrap());
        assert!(!dir.join("example.org-Mine").exists(), "its list goes with it");
        assert!(!sources.remove("Mine").unwrap());
        assert_eq!(Sources::open(&dir).unwrap().list(), default_sources().as_slice());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
