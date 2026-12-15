// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Refreshing, listing and installing from a repository made in a temporary folder from ebsword's fixture modules
//! (public domain, or our own), served by `FolderFetch`: `KJVZip` as a package, the others file by file from listings
//! in Apache's form. Offline.

use std::cell::Cell;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ebfetch::{Configuration, Error, Fetch, FetchError, FolderFetch, Installer, Source, Status};
use ebmodules::Library;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ebsword/tests/fixtures")
}

fn temp(name: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "ebiblia-fetch-test-{name}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn files_under(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// An Apache-style listing of a folder, as crosswire.org serves it.
fn listing(folder: &Path) -> String {
    let mut rows = String::from(
        "<table><tr><th><a href=\"?C=N;O=D\">Name</a></th></tr>\n<tr><td><a href=\"/sword/\">Parent Directory</a></td></tr>\n",
    );
    let mut names: Vec<_> = fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).collect();
    names.sort();
    for p in names {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if name == "index.html" {
            continue;
        }
        if p.is_dir() {
            rows.push_str(&format!("<tr><td><a href=\"{name}/\">{name}/</a></td><td align=\"right\">  - </td></tr>\n"));
        } else {
            let size = fs::metadata(&p).unwrap().len();
            rows.push_str(&format!(
                "<tr><td><a href=\"{name}\">{name}</a></td><td align=\"right\">2026-12-02 10:00  </td><td align=\"right\">{size}</td><td>&nbsp;</td></tr>\n"
            ));
        }
    }
    rows + "</table>"
}

/// The repository `https://example.org/sword/` under `root`: the fixtures' confs as `mods.d.tar.gz`, their modules'
/// files with listings, and `packages/KJVZip.zip`.
fn repository(root: &Path) -> PathBuf {
    let repo = root.join("example.org/sword");
    fs::create_dir_all(&repo).unwrap();
    let fixtures = fixtures();
    // mods.d.tar.gz
    let gz = flate2::write::GzEncoder::new(fs::File::create(repo.join("mods.d.tar.gz")).unwrap(), Default::default());
    let mut tar = tar::Builder::new(gz);
    for p in files_under(&fixtures.join("mods.d")) {
        if p.extension().is_some_and(|e| e == "conf") {
            tar.append_path_with_name(&p, Path::new("mods.d").join(p.file_name().unwrap())).unwrap();
        }
    }
    tar.into_inner().unwrap().finish().unwrap();
    // the modules' files, every folder with its listing
    for p in files_under(&fixtures.join("modules")) {
        let to = repo.join(p.strip_prefix(&fixtures).unwrap());
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(&p, &to).unwrap();
    }
    let mut folders = vec![repo.join("modules")];
    while let Some(f) = folders.pop() {
        for e in fs::read_dir(&f).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                folders.push(p);
            }
        }
        fs::write(f.join("index.html"), listing(&f)).unwrap();
    }
    // KJVZip's package: its conf and its files, as CrossWire packs them
    fs::create_dir_all(repo.join("packages")).unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(repo.join("packages/KJVZip.zip")).unwrap());
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mods.d/kjvzip.conf", options).unwrap();
    zip.write_all(&fs::read(fixtures.join("mods.d/kjvzip.conf")).unwrap()).unwrap();
    for p in files_under(&fixtures.join("modules/texts/kjvzip")) {
        zip.start_file(p.strip_prefix(&fixtures).unwrap().to_string_lossy(), options).unwrap();
        zip.write_all(&fs::read(&p).unwrap()).unwrap();
    }
    zip.finish().unwrap();
    repo
}

/// `FolderFetch`, recording the URLs asked for.
struct Recording {
    inner: FolderFetch,
    asked: Mutex<Vec<String>>,
}

impl Fetch for Recording {
    fn fetch(
        &self,
        url: &str,
        progress: ebfetch::fetch::Progress,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>, FetchError> {
        self.asked.lock().unwrap().push(url.to_string());
        self.inner.fetch(url, progress, cancelled)
    }
}

struct Setup {
    root: PathBuf,
    fetch: Arc<Recording>,
    installer: Installer,
    library: Library,
}

fn setup(name: &str) -> Setup {
    let root = temp(name);
    repository(&root.join("web"));
    let fetch = Arc::new(Recording { inner: FolderFetch::new(&root.join("web")), asked: Mutex::new(Vec::new()) });
    let mut installer = Installer::open(&root.join("installer"), Configuration::default(), fetch.clone()).unwrap();
    installer.sources_mut().add(Source::sword("example.org-Test", "Test", "https://example.org/sword/")).unwrap();
    fs::create_dir_all(root.join("library/mods.d")).unwrap();
    let library = Library::open(&root.join("library")).unwrap();
    Setup { root, fetch, installer, library }
}

fn never() -> bool {
    false
}

#[test]
fn refresh_and_offered() {
    let s = setup("offered");
    assert!(matches!(s.installer.offered("Test", &s.library), Err(Error::NotRefreshed(_))));
    let mut last = (0, 0);
    s.installer.refresh("Test", &mut |d, t| last = (d, t), &never).unwrap();
    assert!(last.0 > 0 && last.0 == last.1, "progress reported: {last:?}");
    assert_eq!(s.fetch.asked.lock().unwrap().as_slice(), ["https://example.org/sword/mods.d.tar.gz"]);
    let offered = s.installer.offered("Test", &s.library).unwrap();
    let names: Vec<&str> = offered.iter().map(|o| o.module.name()).collect();
    let expected = Library::open(&fixtures()).unwrap();
    assert_eq!(names, expected.names());
    assert!(offered.iter().all(|o| o.status == Status::New));
    let _ = fs::remove_dir_all(&s.root);
}

/// The installed module's files are the fixture's, and its conf the source's with the source named after it.
fn check_installed(s: &Setup, name: &str, conf: &str, folder: &str) {
    let fixtures = fixtures();
    for p in files_under(&fixtures.join(folder)) {
        let mine = s.root.join("library").join(p.strip_prefix(&fixtures).unwrap());
        assert_eq!(fs::read(&mine).unwrap(), fs::read(&p).unwrap(), "{}", mine.display());
    }
    let installed = fs::read(s.root.join("library/mods.d").join(conf)).unwrap();
    let mut expected = b"\n".to_vec();
    expected.extend(fs::read(fixtures.join("mods.d").join(conf)).unwrap());
    if !expected.ends_with(b"\n") {
        expected.push(b'\n');
    }
    expected.extend(b"InstallSourceCaption=Test\nInstallSourceID=example.org-Test\n\n");
    assert_eq!(String::from_utf8_lossy(&installed), String::from_utf8_lossy(&expected), "{name}'s conf");
}

#[test]
fn install_from_a_package() {
    let mut s = setup("package");
    s.installer.refresh("Test", &mut |_, _| {}, &never).unwrap();
    s.fetch.asked.lock().unwrap().clear();
    let mut last = (0, 0);
    let installed = s.installer.install("Test", "KJVZip", &mut s.library, &mut |d, t| last = (d, t), &never).unwrap();
    assert_eq!(installed.len(), 1);
    assert!(installed[0].outcome.is_ok(), "{:?}", installed[0].outcome);
    assert_eq!(s.fetch.asked.lock().unwrap().as_slice(), ["https://example.org/sword/packages/KJVZip.zip"]);
    assert!(last.0 > 0);
    check_installed(&s, "KJVZip", "kjvzip.conf", "modules/texts/kjvzip");
    assert!(!files_under(&s.root.join("library")).iter().any(|p| p.to_string_lossy().contains(".ebiblia-fetch")));
    let offered = s.installer.offered("Test", &s.library).unwrap();
    assert_eq!(offered.iter().find(|o| o.module.name() == "KJVZip").unwrap().status, Status::Same);
    let _ = fs::remove_dir_all(&s.root);
}

#[test]
fn install_file_by_file() {
    let mut s = setup("files");
    s.installer.refresh("Test", &mut |_, _| {}, &never).unwrap();
    for (name, conf, folder) in
        [("KJVRaw", "kjvraw.conf", "modules/texts/kjvraw"), ("DictZip", "dictzip.conf", "modules/lexdict/dictzip")]
    {
        s.fetch.asked.lock().unwrap().clear();
        let mut last = (0, 0);
        let installed = s.installer.install("Test", name, &mut s.library, &mut |d, t| last = (d, t), &never).unwrap();
        assert!(installed[0].outcome.is_ok(), "{name}: {:?}", installed[0].outcome);
        let asked = s.fetch.asked.lock().unwrap().clone();
        assert_eq!(asked[0], format!("https://example.org/sword/packages/{name}.zip"));
        assert_eq!(asked[1], format!("https://example.org/sword/{folder}/"));
        assert_eq!(asked.len(), 2 + files_under(&fixtures().join(folder)).len());
        assert!(last.0 > 0 && last.0 == last.1, "{name}: {last:?}");
        check_installed(&s, name, conf, folder);
    }
    let _ = fs::remove_dir_all(&s.root);
}

#[test]
fn versions_against_the_installed_copy() {
    let mut s = setup("versions");
    s.installer.refresh("Test", &mut |_, _| {}, &never).unwrap();
    s.installer.install("Test", "KJVZip", &mut s.library, &mut |_, _| {}, &never).unwrap();
    let conf = s.root.join("library/mods.d/kjvzip.conf");
    let original = fs::read_to_string(&conf).unwrap();
    let offered_version =
        Library::open(&fixtures()).unwrap().module("KJVZip").unwrap().version().unwrap_or("1.0").to_string();
    for (installed, status) in
        [("0.1", Status::Updated), ("99", Status::Older), (offered_version.as_str(), Status::Same)]
    {
        let text: Vec<&str> = original.lines().filter(|l| !l.starts_with("Version=")).collect();
        fs::write(&conf, format!("{}\nVersion={installed}\n", text.join("\n").trim_end())).unwrap();
        s.library.reload().unwrap();
        let offered = s.installer.offered("Test", &s.library).unwrap();
        assert_eq!(
            offered.iter().find(|o| o.module.name() == "KJVZip").unwrap().status,
            status,
            "installed {installed}"
        );
    }
    let _ = fs::remove_dir_all(&s.root);
}

#[test]
fn cancelling_and_errors() {
    let mut s = setup("errors");
    s.installer.refresh("Test", &mut |_, _| {}, &never).unwrap();
    let asked = Cell::new(0);
    let cancel_after_listing = || {
        asked.set(asked.get() + 1);
        asked.get() > 2
    };
    let e = s.installer.install("Test", "KJVRaw", &mut s.library, &mut |_, _| {}, &cancel_after_listing).unwrap_err();
    assert_eq!(e.code(), -1, "{e}");
    assert!(s.library.names().is_empty());
    assert!(!files_under(&s.root.join("library")).iter().any(|p| p.to_string_lossy().contains(".ebiblia-fetch")));
    let e = s.installer.install("Test", "NoSuchModule", &mut s.library, &mut |_, _| {}, &never).unwrap_err();
    assert!(matches!(e, Error::NotOffered(_)), "{e}");
    let e = s.installer.refresh("Nowhere", &mut |_, _| {}, &never).unwrap_err();
    assert!(matches!(e, Error::NoSource(_)), "{e}");
    // a source that serves nothing: an HTTP error, and the list kept before stays
    s.installer.sources_mut().add(Source::sword("gone", "Gone", "https://gone.example.org/sword")).unwrap();
    let e = s.installer.refresh("Gone", &mut |_, _| {}, &never).unwrap_err();
    assert_eq!(e.code(), -5, "{e}");
    s.installer.sources_mut().add(Source::sword("ftp", "FTP", "ftp://ftp.example.org/sword")).unwrap();
    let e = s.installer.refresh("FTP", &mut |_, _| {}, &never).unwrap_err();
    assert_eq!(e.code(), -9, "{e}");
    let _ = fs::remove_dir_all(&s.root);
}

#[test]
fn sources_are_found_in_the_configurations_lists() {
    let root = temp("lists");
    let web = root.join("web/example.org");
    fs::create_dir_all(&web).unwrap();
    fs::write(
        web.join("master.conf"),
        "[Repos]\n1=HTTPSPackagePreference=One|one.example|/sword\n2=FTPSource=Two|two.example|/\n",
    )
    .unwrap();
    fs::write(
        web.join("more.json"),
        r#"{"version": 1, "sourceLists": [{"format": "sources", "url": "https://example.org/never.json"}], "sources": [
            {"id": "three", "caption": "Three", "format": "usfm", "catalogue": "https://three.example/c.csv", "download": "https://three.example/{id}.zip"}]}"#,
    )
    .unwrap();
    let list = |format: &str, name: &str| format!(r#"{{"format": "{format}", "url": "https://example.org/{name}"}}"#);
    let configuration = |lists: &[String]| {
        let text = format!(
            r#"{{"version": 1, "sourceLists": [{}], "sources": [{{"id": "own", "caption": "Own", "format": "sword", "url": "https://own.example/"}}]}}"#,
            lists.join(",")
        );
        Configuration::parse(text.as_bytes()).unwrap()
    };
    let lists = [
        list("sword-master-list", "gone.conf"),
        list("sword-master-list", "master.conf"),
        list("sources", "more.json"),
    ];
    let fetch = Arc::new(Recording { inner: FolderFetch::new(&root.join("web")), asked: Mutex::new(Vec::new()) });
    let mut installer = Installer::open(&root.join("installer"), configuration(&lists), fetch.clone()).unwrap();
    let (found, failure) = installer.fetch_source_lists(&never);
    assert_eq!(failure.unwrap().code(), -5, "a list that is gone is told of, and does not stop the others");
    assert_eq!(installer.merge_sources(found).unwrap(), ["One", "Three"], "a source by FTP only is left out");
    let captions: Vec<&str> = installer.sources().list().iter().map(|s| s.caption.as_str()).collect();
    assert_eq!(captions, ["Own", "One", "Three"]);
    assert_eq!(fetch.asked.lock().unwrap().len(), 3, "the lists of a list are not followed");
    let e = installer.refresh("Three", &mut |_, _| {}, &never).unwrap_err();
    assert!(matches!(e, Error::WrongFormat(_)), "{e}");
    installer.reset_sources().unwrap();
    assert_eq!(installer.sources().list().len(), 1);
    let _ = fs::remove_dir_all(&root);
}
