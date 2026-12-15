// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! eBible.org's part, offline: a repository made in a temporary folder (a catalogue, and zips of USFM written for the
//! test, with the KJV's public-domain wording), served by `FolderFetch`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use ebfetch::{Configuration, Error, FolderFetch, Installer, Offers, Source};
use ebmodules::Library;

fn temp(name: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "ebiblia-usfm-{name}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

const CATALOGUE: &str = "languageCode,translationId,languageName,languageNameInEnglish,title,description,Redistributable,Copyright,UpdateDate,OTbooks,NTbooks,DCbooks,textDirection,downloadable,shortTitle\n\
    eng,eng-test,English,English,Test Bible,Two books,True,public domain,2026-12-02,1,1,0,ltr,True,TEST\n\
    eng,eng-front,English,English,Front matter only,,True,,2026-12-02,0,0,0,ltr,True,FRONT\n";

fn zip(path: &Path, files: &[(&str, &str)]) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, text) in files {
        zip.start_file(*name, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

struct Setup {
    root: PathBuf,
    installer: Installer,
    library: Library,
    source: Source,
}

fn setup(name: &str) -> Setup {
    let root = temp(name);
    let web = root.join("web/example.org/Scriptures");
    fs::create_dir_all(&web).unwrap();
    fs::write(web.join("translations.csv"), CATALOGUE).unwrap();
    zip(
        &web.join("eng-test_usfm.zip"),
        &[
            ("00-FRTeng-test.usfm", "\\id FRT front matter\n\\mt Test Bible\n"),
            (
                "02-GENeng-test.usfm",
                "\\id GEN Test\n\\h Genesis\n\\c 1\n\\v 1 In the beginning God created the heaven and the earth.\n",
            ),
            (
                "70-MATeng-test.usfm",
                "\\id MAT Test\n\\h Matthew\n\\c 1\n\\v 1 The book of the generation of Jesus Christ.\n",
            ),
            ("copr.htm", "<p>public domain</p>"),
        ],
    );
    zip(&web.join("eng-front_usfm.zip"), &[("00-FRTeng-front.usfm", "\\id FRT front matter\n")]);
    let installer = Installer::open(
        &root.join("installer"),
        Configuration::default(),
        Arc::new(FolderFetch::new(&root.join("web"))),
    )
    .unwrap();
    fs::create_dir_all(root.join("library/mods.d")).unwrap();
    let library = Library::open_with_usfm(&root.join("library"), &root.join("USFM")).unwrap();
    let source = Source {
        id: "test-usfm".into(),
        caption: "Test".into(),
        offers: Offers::Usfm {
            homepage: None,
            catalogue: "https://example.org/Scriptures/translations.csv".into(),
            download: "https://example.org/Scriptures/{id}_usfm.zip".into(),
            details: None,
        },
    };
    Setup { root, installer, library, source }
}

fn never() -> bool {
    false
}

#[test]
fn catalogue_kept_and_refreshed() {
    let s = setup("catalogue");
    let records = s.installer.usfm_catalogue(&s.source, false, &never).unwrap();
    assert_eq!(records.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["eng-test", "eng-front"]);
    assert_eq!(records[0].repository_id.as_deref(), Some("test-usfm"));
    // the kept copy answers without the network
    fs::remove_file(s.root.join("web/example.org/Scriptures/translations.csv")).unwrap();
    assert_eq!(s.installer.usfm_catalogue(&s.source, false, &never).unwrap(), records);
    let e = s.installer.usfm_catalogue(&s.source, true, &never).unwrap_err();
    assert_eq!(e.code(), -5, "{e}");
    let _ = fs::remove_dir_all(&s.root);
}

#[test]
fn install_list_replace_remove() {
    let mut s = setup("install");
    let records = s.installer.usfm_catalogue(&s.source, false, &never).unwrap();
    assert!(s.installer.usfm_download_size(&s.source, "eng-test").unwrap() > 0);
    let mut last = (0, 0);
    let bible =
        s.installer.install_usfm(&s.source, &records[0], &mut s.library, &mut |d, t| last = (d, t), &never).unwrap();
    assert!(last.0 > 0);
    assert_eq!(bible.folder, s.root.join("USFM/eng-test"));
    for f in ["00-FRTeng-test.usfm", "02-GENeng-test.usfm", "70-MATeng-test.usfm", "copr.htm", "ebible.json"] {
        assert!(bible.folder.join(f).is_file(), "{f}");
    }
    let listed = s.library.usfm_bibles();
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (listed[0].name(), listed[0].title(), listed[0].record.short_name().as_str()),
        ("eng-test", "Test Bible", "TEST")
    );
    assert_eq!(ebmodules::usfm::books_in(&bible.folder).unwrap(), ["GEN", "MAT"]);
    // installed again: in place of the first copy
    fs::write(bible.folder.join("left-over.txt"), "x").unwrap();
    s.installer.install_usfm(&s.source, &records[0], &mut s.library, &mut |_, _| {}, &never).unwrap();
    assert!(!bible.folder.join("left-over.txt").exists());
    assert!(fs::read_dir(s.root.join("USFM")).unwrap().all(|e| !e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with('.')));
    s.library.remove("eng-test").unwrap();
    assert!(s.library.usfm_bibles().is_empty() && !bible.folder.exists());
    assert!(s.library.remove("eng-test").is_err());
    let _ = fs::remove_dir_all(&s.root);
}

#[test]
fn refused_and_cancelled() {
    let mut s = setup("refused");
    let records = s.installer.usfm_catalogue(&s.source, false, &never).unwrap();
    let e = s.installer.install_usfm(&s.source, &records[1], &mut s.library, &mut |_, _| {}, &never).unwrap_err();
    assert!(matches!(e, Error::BadDownload(_)), "{e}");
    let e = s.installer.install_usfm(&s.source, &records[0], &mut s.library, &mut |_, _| {}, &|| true).unwrap_err();
    assert_eq!(e.code(), -1, "{e}");
    assert!(s.library.usfm_bibles().is_empty());
    let left: Vec<_> =
        fs::read_dir(s.root.join("USFM")).map(|d| d.flatten().map(|e| e.file_name()).collect()).unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
    let _ = fs::remove_dir_all(&s.root);
}
