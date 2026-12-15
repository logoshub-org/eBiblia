// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Over the network, through the system's curl (`CurlFetch`): CrossWire's master list and repository, installing a small
//! public-domain module, and eBible.org's catalogue and a Bible. Not run by `cargo test`; run weekly
//! (`.github/workflows/weekly.yml`) and by hand:
//!
//! ```text
//! cargo test --release -p ebfetch --features curl --test network -- --ignored
//! ```

#![cfg(feature = "curl")]

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use ebfetch::{Configuration, CurlFetch, Fetch, FetchError, Installer, Status};
use ebmodules::Library;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ebiblia-network-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("library/mods.d")).unwrap();
    dir
}

fn never() -> bool {
    false
}

#[test]
#[ignore = "needs the network"]
fn crosswire() {
    let root = temp("crosswire");
    let mut installer =
        Installer::open(&root.join("installer"), Configuration::default(), Arc::new(CurlFetch::default())).unwrap();
    let added = {
        let (found, failure) = installer.fetch_source_lists(&never);
        assert!(failure.is_none(), "{failure:?}");
        installer.merge_sources(found).unwrap()
    };
    assert!(added.iter().any(|c| c == "CrossWire Attic"), "the master list: {added:?}");
    installer.refresh("CrossWire (https)", &mut |_, _| {}, &never).unwrap();
    let mut library = Library::open(&root.join("library")).unwrap();
    let offered = installer.offered("CrossWire (https)", &library).unwrap();
    assert!(offered.len() > 300 && offered.iter().any(|o| o.module.name() == "KJV"), "{} offered", offered.len());
    // a small public-domain glossary, from its package
    let installed = installer.install("CrossWire (https)", "en_eu", &mut library, &mut |_, _| {}, &never).unwrap();
    assert!(installed[0].outcome.is_ok(), "{:?}", installed[0].outcome);
    assert!(library.module("en_eu").is_some());
    let offered = installer.offered("CrossWire (https)", &library).unwrap();
    assert_eq!(offered.iter().find(|o| o.module.name() == "en_eu").unwrap().status, Status::Same);
    let _ = fs::remove_dir_all(&root);
}

#[test]
#[ignore = "needs the network"]
fn ebible() {
    let root = temp("ebible");
    let installer =
        Installer::open(&root.join("installer"), Configuration::default(), Arc::new(CurlFetch::default())).unwrap();
    let source = installer.sources().get("eBible.org").unwrap();
    let records = installer.usfm_catalogue(source, true, &never).unwrap();
    assert!(records.len() > 1000, "{} Bibles", records.len());
    // the Byzantine Greek New Testament (public domain, a small download)
    let record = records.iter().find(|r| r.id == "grcmt").expect("grcmt in the catalogue");
    assert!(installer.usfm_download_size(source, &record.id).unwrap_or(0) > 100_000);
    let mut library = Library::open_with_usfm(&root.join("library"), &root.join("USFM")).unwrap();
    let bible = installer.install_usfm(source, record, &mut library, &mut |_, _| {}, &never).unwrap();
    assert_eq!(ebmodules::usfm::books_in(&bible.folder).unwrap().len(), 27);
    let _ = fs::remove_dir_all(&root);
}

#[test]
#[ignore = "needs the network"]
fn errors() {
    let curl = CurlFetch::default();
    let missing =
        curl.fetch("https://crosswire.org/ftpmirror/pub/sword/raw/packages/NoSuchModule.zip", &mut |_, _| {}, &never);
    assert_eq!(missing, Err(FetchError::Status(404)));
    let nowhere = curl.fetch("https://no-such-host.invalid/", &mut |_, _| {}, &never);
    assert!(matches!(nowhere, Err(FetchError::Other(_))), "{nowhere:?}");
    let seen = std::cell::Cell::new(0);
    let cancelled =
        curl.fetch("https://ebible.org/Scriptures/translations.csv", &mut |d, _| seen.set(d), &|| seen.get() > 0);
    assert_eq!(cancelled, Err(FetchError::Cancelled));
}
