// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `fetchdump <folder> <web root> refresh <caption>` | `list <caption> <library>` | `install <caption> <library>
//! <Module>`: ebfetch's installer on the sources file in `<folder>`, its requests served from `<web root>`
//! (`FolderFetch`), printed in the format of the workspace's `tools/swordkit_install_probe.cpp` for comparing with
//! SwordKit's install manager (`tools/parity_fetch.sh`): "fetch <url> <code> <bytes>" for each request, "result <code>",
//! and for `list` "module <name>|<status>|<version>|<category>|<language>|<description>" as SWORD's list gave them
//! (the status "*" new, "+" updated, "-" older, " " the same).
//!
//! `fetchdump catalogue <translations.csv> <repository id>`: the records `parse_catalogue` gives, as JSON.
//! `fetchdump usfm <web root> <installer folder> <USFM folder> <id>`: eBible.org's Bible installed from the web root.

use std::path::Path;
use std::sync::Arc;

use ebfetch::fetch::Progress;
use ebfetch::{Configuration, Error, Fetch, FetchError, FolderFetch, Installer, Status};
use ebmodules::Library;

struct Printing(FolderFetch);

impl Fetch for Printing {
    fn fetch(&self, url: &str, progress: Progress, cancelled: &dyn Fn() -> bool) -> Result<Vec<u8>, FetchError> {
        let result = self.0.fetch(url, progress, cancelled);
        let code = match &result {
            Ok(_) => 0,
            Err(e) => Error::Fetch(e.clone()).code(),
        };
        println!("fetch {url} {code} {}", result.as_ref().map_or(0, Vec::len));
        result
    }
}

fn library(path: &str) -> Library {
    std::fs::create_dir_all(Path::new(path).join("mods.d")).unwrap();
    Library::open(Path::new(path)).unwrap()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `fetchdump catalogue <translations.csv> <repository id>`: the records parse_catalogue gives, as JSON
    if args.len() == 3 && args[0] == "catalogue" {
        let csv = std::fs::read(&args[1]).unwrap();
        let records = ebfetch::parse_catalogue(&String::from_utf8_lossy(&csv), Some(&args[2]));
        println!("{}", serde_json::to_string(&records).unwrap());
        return;
    }
    // `fetchdump usfm <web root> <installer folder> <USFM folder> <id>`: installs eBible.org's Bible <id> (its catalogue
    // and zip served from the web root) into the USFM folder; "result <code>"
    if args.len() == 5 && args[0] == "usfm" {
        let installer = Installer::open(
            Path::new(&args[2]),
            Configuration::default(),
            Arc::new(FolderFetch::new(Path::new(&args[1]))),
        )
        .unwrap();
        let source = installer.sources().get("eBible.org").unwrap();
        let never = || false;
        let root = Path::new(&args[2]).join("library");
        std::fs::create_dir_all(root.join("mods.d")).unwrap();
        let mut library = Library::open_with_usfm(&root, Path::new(&args[3])).unwrap();
        let code = installer.usfm_catalogue(source, true, &never).and_then(|records| {
            let record = records.iter().find(|r| r.id == args[4]).ok_or_else(|| Error::NotOffered(args[4].clone()))?;
            installer.install_usfm(source, record, &mut library, &mut |_, _| {}, &never)
        });
        println!("result {}", code.err().map_or(0, |e| e.code()));
        return;
    }
    if args.len() < 4 {
        eprintln!("usage: fetchdump <folder> <web root> refresh <caption> | list <caption> <library> | install <caption> <library> <Module>");
        std::process::exit(2);
    }
    let fetch = Arc::new(Printing(FolderFetch::new(Path::new(&args[1]))));
    let installer = Installer::open(Path::new(&args[0]), Configuration::default(), fetch).unwrap();
    let never = || false;
    let code = |r: Result<(), Error>| r.err().map_or(0, |e| e.code());
    match (args[2].as_str(), args.len()) {
        ("refresh", 4) => println!("result {}", code(installer.refresh(&args[3], &mut |_, _| {}, &never))),
        ("list", 5) => {
            for o in installer.offered(&args[3], &library(&args[4])).unwrap() {
                let m = &o.module;
                let status = match o.status {
                    Status::New => "*",
                    Status::Updated => "+",
                    Status::Older => "-",
                    Status::Same => " ",
                };
                // SWORD's list gives the category, or the type when there is none
                let category = m.category().filter(|c| !c.is_empty()).unwrap_or(m.sword_type());
                println!(
                    "module {}|{status}|{}|{category}|{}|{}",
                    m.name(),
                    m.version().unwrap_or(""),
                    // SWORD's list gives "en" for a module with no Lang
                    m.language().unwrap_or("en"),
                    m.description()
                );
            }
        }
        ("install", 6) => {
            let mut lib = library(&args[4]);
            let result = installer.install(&args[3], &args[5], &mut lib, &mut |_, _| {}, &never);
            let code = match &result {
                Ok(installed) => match installed.iter().find(|i| i.name == args[5]).map(|i| &i.outcome) {
                    Some(Ok(())) => 0,
                    Some(Err(e)) => {
                        println!("refused {e}");
                        -10
                    }
                    None => -10,
                },
                Err(e) => e.code(),
            };
            println!("result {code}");
        }
        _ => {
            eprintln!("bad arguments");
            std::process::exit(2);
        }
    }
}
