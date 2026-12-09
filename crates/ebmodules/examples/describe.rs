// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! `describe <folder> [<file name>]`: what `usfm::describe` makes of an unpacked USFM Bible with no catalogue, as JSON
//! with where it came from ("copr" or "books").

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let d = ebmodules::usfm::describe(std::path::Path::new(&args[0]), args.get(1).map(String::as_str), &[]).unwrap();
    let from = match d.from {
        ebmodules::usfm::DescribedFrom::Catalogue => "catalogue",
        ebmodules::usfm::DescribedFrom::Copr => "copr",
        ebmodules::usfm::DescribedFrom::Books => "books",
    };
    println!("{from} {}", String::from_utf8(d.record.encode()).unwrap());
}
