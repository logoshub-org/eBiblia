// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Builds a module's index (read by ebsword, a dev-dependency: this tool is never part of the library) or a USFM Bible's,
//! reports how long it took and how large it is, then runs each query given (one a line on stdin when none is) and
//! prints its hits, "Book chapter:verse" a line (" title" after a psalm's title), or when it finds none, "Did you mean
//! …?" and the closest words.
//!
//! usage: search <module root> <conf> <index folder> [query ...]
//!        search --usfm <folder> <index folder> [query ...]
//!        add --range ot|nt|<OSIS book> before the queries to search part of it; or begin a query with "[ot] ",
//!        "[nt] " or "[<OSIS book>] " for that query alone

use ebsearch::{index_usfm, BookRef, IndexBuilder, Range, Search, SearchIndex};
use ebsword::VerseModule;
use ebtext::{parse_chapter, ModuleFacts, SourceType};
use std::io::BufRead;
use std::path::Path;
use std::time::Instant;

fn size(folder: &Path) -> u64 {
    std::fs::read_dir(folder).unwrap().filter_map(|e| e.ok()?.metadata().ok()).map(|m| m.len()).sum()
}

fn build_module(root: &Path, conf: &Path, folder: &Path) -> SearchIndex {
    let mut module = VerseModule::open(root, conf).expect("open");
    let source = module.conf.get("SourceType").map(str::to_string);
    let facts = ModuleFacts {
        source_type: SourceType::from_conf(source.as_deref()),
        osis_q_to_tick: module.conf.get("OSISqToTick") != Some("false"),
    };
    let driver = module.conf.get("ModDrv").unwrap_or("").to_ascii_lowercase();
    let commentary = driver == "zcom" || driver == "rawcom";
    let mut builder = IndexBuilder::create(folder).expect("create");
    for (index, book) in module.system.books.iter().enumerate() {
        let reference = BookRef {
            index: index as u32,
            osis: book.osis.to_string(),
            new_testament: book.testament == ebsword::Testament::New,
        };
        for chapter in 1..=book.chapters() {
            let read = module.chapter_of(book, chapter).expect("chapter");
            let entries: Vec<(u32, &str)> = read
                .entries
                .iter()
                .map(|e| (e.verse as u32, &read.text[e.start as usize..(e.start + e.len) as usize]))
                .collect();
            if let Some(parsed) = parse_chapter(&entries, facts, commentary) {
                builder.add_chapter(&reference, chapter as u32, &parsed).expect("add");
            }
        }
    }
    builder.finish().expect("finish")
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut range = Range::All;
    if let Some(at) = args.iter().position(|a| a == "--range") {
        range = match args.get(at + 1).map(String::as_str) {
            Some("ot") => Range::OldTestament,
            Some("nt") => Range::NewTestament,
            Some(book) => Range::Book(book.to_string()),
            None => Range::All,
        };
        args.drain(at..(at + 2).min(args.len()));
    }
    let started = Instant::now();
    let (index, folder, queries) = if args.first().map(String::as_str) == Some("--usfm") && args.len() >= 3 {
        let folder = Path::new(&args[2]).to_path_buf();
        (index_usfm(Path::new(&args[1]), &folder, |_| {}).expect("index").expect("a USFM Bible"), folder, &args[3..])
    } else if args.len() >= 3 {
        let folder = Path::new(&args[2]).to_path_buf();
        (build_module(Path::new(&args[0]), Path::new(&args[1]), &folder), folder, &args[3..])
    } else {
        eprintln!("usage: search <module root> <conf> <index folder> [query ...] | search --usfm <folder> <index folder> [query ...]");
        std::process::exit(2);
    };
    eprintln!(
        "built in {:.1} s: {} verses and titles, {:.1} MB",
        started.elapsed().as_secs_f64(),
        index.len(),
        size(&folder) as f64 / 1e6
    );
    let queries: Vec<String> = if queries.is_empty() {
        std::io::stdin().lock().lines().map_while(Result::ok).collect()
    } else {
        queries.to_vec()
    };
    for line in queries {
        // "[ot] …", "[nt] …", "[John] …": that query in part of the module
        let (query, range) = match line.strip_prefix('[').and_then(|rest| rest.split_once("] ")) {
            Some(("ot", q)) => (q.to_string(), Range::OldTestament),
            Some(("nt", q)) => (q.to_string(), Range::NewTestament),
            Some((book, q)) => (q.to_string(), Range::Book(book.to_string())),
            None => (line.clone(), range.clone()),
        };
        let started = Instant::now();
        let hits = index.search(&Search::new(&query), &range).expect("search");
        println!("query {line}: {} hits in {:.1} ms", hits.len(), started.elapsed().as_secs_f64() * 1000.0);
        if hits.is_empty() {
            let started = Instant::now();
            let suggestions = index.suggestions(&Search::new(&query), 5).expect("suggestions");
            let line = index.did_you_mean(&Search::new(&query)).expect("did you mean");
            println!(
                "did you mean: {} ({:.1} ms)",
                line.as_deref().unwrap_or("-"),
                started.elapsed().as_secs_f64() * 1000.0
            );
            for s in suggestions {
                println!("  {}: {}", s.word, s.candidates.join(", "));
            }
        }
        for hit in hits {
            println!("{} {}:{}{}", hit.osis, hit.chapter, hit.verse, if hit.title { " title" } else { "" });
        }
    }
}
