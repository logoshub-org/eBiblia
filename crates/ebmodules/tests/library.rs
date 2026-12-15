// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The library at work in temporary folders: listing, kinds, installing from a folder and a zip, removing, keys.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use ebmodules::{InstallError, Kind, Library};

/// A folder of its own under the target directory, emptied.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("ebmodules").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// A source folder laid out as a library: a Bible, a dictionary sharing nothing, a general book, an LZSS Bible, a
/// locked Bible.
fn source(dir: &Path) {
    write(&dir.join("mods.d/bible.conf"), b"[Bible]\nModDrv=zText\nCompressType=ZIP\nDataPath=./modules/texts/ztext/bible/\nDescription=A Bible\nLang=en\nGlobalOptionFilter=OSISStrongs\n");
    write(&dir.join("modules/texts/ztext/bible/ot.bzs"), b"ot");
    write(&dir.join("modules/texts/ztext/bible/sub/extra"), b"x");
    write(
        &dir.join("mods.d/dict.conf"),
        b"[Dict]\nModDrv=RawLD4\nDataPath=./modules/lexdict/rawld4/dict/dict\nCategory=Daily Devotional\n",
    );
    write(&dir.join("modules/lexdict/rawld4/dict/dict.idx"), b"i");
    write(&dir.join("modules/lexdict/rawld4/dict/dict.dat"), b"d");
    write(
        &dir.join("mods.d/book.conf"),
        b"[Book]\nModDrv=RawGenBook\nDataPath=./modules/genbook/rawgenbook/book/book\n",
    );
    write(&dir.join("modules/genbook/rawgenbook/book/book.bdt"), b"b");
    write(&dir.join("mods.d/lzss.conf"), b"[Lzss]\nModDrv=zText\nDataPath=./modules/texts/ztext/lzss/\n");
    write(&dir.join("modules/texts/ztext/lzss/ot.bzs"), b"l");
    write(
        &dir.join("mods.d/locked.conf"),
        b"[Locked]\r\nModDrv=zText\r\nCompressType=ZIP\r\nDataPath=./modules/texts/ztext/locked/\r\nCipherKey=\r\n",
    );
    write(&dir.join("modules/texts/ztext/locked/ot.bzs"), b"k");
}

fn outcomes(results: &[ebmodules::Installed]) -> Vec<(String, &'static str)> {
    results
        .iter()
        .map(|r| {
            let o = match &r.outcome {
                Ok(()) => "installed",
                Err(InstallError::Refused(_)) => "refused",
                Err(InstallError::Missing) => "missing",
                Err(InstallError::Io(_)) => "io",
            };
            (r.name.clone(), o)
        })
        .collect()
}

#[test]
fn installing_from_a_folder_lists_and_refuses() {
    let src = scratch("folder-src");
    source(&src);
    let root = scratch("folder-lib");
    let mut library = Library::open(&root).unwrap();
    assert!(library.names().is_empty());
    let results = library.install_from_folder(&src).unwrap();
    assert_eq!(
        outcomes(&results),
        [
            ("Bible".into(), "installed"),
            ("Book".into(), "refused"),
            ("Dict".into(), "installed"),
            ("Locked".into(), "installed"),
            ("Lzss".into(), "refused"),
        ]
    );
    assert_eq!(library.names(), ["Bible", "Dict", "Locked"]);
    assert!(root.join("modules/texts/ztext/bible/sub/extra").exists(), "the data folder is copied whole");
    assert!(!root.join("modules/genbook").exists());
    let names = |kind| library.modules(kind).iter().map(|m| m.name().to_string()).collect::<Vec<_>>();
    assert_eq!(names(Kind::Bible), ["Bible", "Locked"]);
    assert_eq!(names(Kind::Devotional), ["Dict"]);
    assert!(names(Kind::Dictionary).is_empty());
    assert_eq!(library.with_feature("Strongs").len(), 1);
    let bible = library.module("Bible").unwrap();
    assert_eq!((bible.title(), bible.language(), bible.versification()), ("A Bible", Some("en"), "KJV"));
    assert!(library.module("Locked").unwrap().is_locked());
    assert!(library.is_current());
}

#[test]
fn installing_again_replaces_and_keeps_the_users_key() {
    let src = scratch("again-src");
    source(&src);
    let root = scratch("again-lib");
    let mut library = Library::open(&root).unwrap();
    library.install_from_folder(&src).unwrap();
    library.set_cipher_key("Locked", Some("s3cret key")).unwrap();
    assert_eq!(library.module("Locked").unwrap().cipher_key(), Some("s3cret key"));
    let conf = fs::read(root.join("mods.d/locked.conf")).unwrap();
    assert_eq!(conf, b"[Locked]\r\nModDrv=zText\r\nCompressType=ZIP\r\nDataPath=./modules/texts/ztext/locked/\r\nCipherKey=s3cret key\r\n");

    // a stale file in the old copy, and the new version under another conf name
    write(&root.join("modules/texts/ztext/bible/stale"), b"s");
    fs::rename(src.join("mods.d/bible.conf"), src.join("mods.d/Bible-v2.conf")).unwrap();
    write(
        &src.join("mods.d/Bible-v2.conf"),
        b"[Bible]\nModDrv=zText\nCompressType=ZIP\nDataPath=./modules/texts/ztext/bible/\nVersion=2\n",
    );
    library.install_from_folder(&src).unwrap();
    assert!(!root.join("modules/texts/ztext/bible/stale").exists(), "the old copy goes first");
    assert!(!root.join("mods.d/bible.conf").exists());
    assert_eq!(library.module("Bible").unwrap().version(), Some("2"));
    assert_eq!(library.module("Locked").unwrap().cipher_key(), Some("s3cret key"), "the user's key stays");

    library.set_cipher_key("Locked", None).unwrap();
    assert!(library.module("Locked").unwrap().is_locked());
    assert!(library.set_cipher_key("Bible", Some("k")).is_err(), "not enciphered");
    assert!(library.set_cipher_key("Locked", Some("two\nlines")).is_err());
    assert!(library.set_cipher_key("Locked", Some(" padded")).is_err());
}

#[test]
fn removing_takes_the_conf_and_the_files() {
    let src = scratch("remove-src");
    source(&src);
    let root = scratch("remove-lib");
    let mut library = Library::open(&root).unwrap();
    library.install_from_folder(&src).unwrap();
    library.remove("Dict").unwrap();
    assert_eq!(library.names(), ["Bible", "Locked"]);
    assert!(!root.join("modules/lexdict/rawld4/dict").exists());
    assert!(!root.join("mods.d/dict.conf").exists());
    assert!(library.remove("Dict").is_err());
}

#[test]
fn removing_one_section_of_a_shared_conf_and_folder() {
    let root = scratch("shared-lib");
    // two modules in one conf file, the dictionary's files inside the Bible's folder (as CrossWire's Eusebian)
    write(
        &root.join("mods.d/pair.conf"),
        b"# two modules\n[PairText]\nModDrv=zText\nDataPath=./modules/texts/ztext/pair/\n[PairDict]\nModDrv=zLD\nDataPath=./modules/texts/ztext/pair/pair\nCategory=Utility\n",
    );
    write(&root.join("modules/texts/ztext/pair/ot.bzs"), b"t");
    write(&root.join("modules/texts/ztext/pair/pair.idx"), b"i");
    write(&root.join("modules/texts/ztext/pair/pair.dat"), b"d");
    let mut library = Library::open(&root).unwrap();
    assert_eq!(library.names(), ["PairText"], "a utility module is not listed");
    assert!(library.module("PairDict").is_some(), "but can be looked up");
    library.remove("PairDict").unwrap();
    assert!(!root.join("modules/texts/ztext/pair/pair.idx").exists());
    assert!(root.join("modules/texts/ztext/pair/ot.bzs").exists(), "the other module's files stay");
    assert_eq!(
        fs::read(root.join("mods.d/pair.conf")).unwrap(),
        b"# two modules\n[PairText]\nModDrv=zText\nDataPath=./modules/texts/ztext/pair/\n"
    );
    library.remove("PairText").unwrap();
    assert!(!root.join("mods.d/pair.conf").exists());
    assert!(!root.join("modules/texts/ztext/pair").exists());
}

#[test]
fn installing_from_a_zip_keeps_inside_the_library() {
    let root = scratch("zip-lib");
    let zip_path = scratch("zip-src").join("m.zip");
    {
        let mut zip = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("mods.d/kjv.conf", options).unwrap();
        zip.write_all(b"[KJV]\nModDrv=zText\nCompressType=ZIP\nDataPath=./modules/texts/ztext/kjv/\n").unwrap();
        zip.start_file("modules/texts/ztext/kjv/ot.bzs", options).unwrap();
        zip.write_all(b"ot").unwrap();
        zip.start_file("../escape.txt", options).unwrap();
        zip.write_all(b"no").unwrap();
        zip.finish().unwrap();
    }
    let mut library = Library::open(&root).unwrap();
    let results = library.install_from_zip(&zip_path).unwrap();
    assert_eq!(outcomes(&results), [("KJV".into(), "installed")]);
    assert_eq!(fs::read(root.join("modules/texts/ztext/kjv/ot.bzs")).unwrap(), b"ot");
    assert!(!root.parent().unwrap().join("escape.txt").exists());
    let left: Vec<_> = fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left.len(), 2, "mods.d and modules, the unpacked folder gone: {left:?}");
    assert!(library.install_from_zip(&root.join("mods.d/kjv.conf")).is_err(), "not a zip");
}

#[test]
fn a_change_by_anyone_is_seen() {
    let root = scratch("current-lib");
    write(&root.join("mods.d/a.conf"), b"[A]\nModDrv=RawText\nDataPath=./modules/a/\n");
    let mut library = Library::open(&root).unwrap();
    assert!(library.is_current());
    write(&root.join("mods.d/b.conf"), b"[B]\nModDrv=RawText\nDataPath=./modules/b/\n");
    assert!(!library.is_current());
    library.reload().unwrap();
    assert_eq!(library.names(), ["A", "B"]);
}

fn zip_of(path: &Path, files: &[(&str, &str)]) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, text) in files {
        zip.start_file(*name, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn uploads_of_either_kind() {
    use ebmodules::usfm::DescribedFrom;
    use ebmodules::Upload;
    let root = scratch("upload-lib");
    let usfm = scratch("upload-usfm");
    let src = scratch("upload-src");
    let mut library = Library::open_with_usfm(&root, &usfm).unwrap();
    // a SWORD module
    zip_of(
        &src.join("kjv.zip"),
        &[
            ("mods.d/kjv.conf", "[KJV]\nModDrv=zText\nCompressType=ZIP\nDataPath=./modules/texts/ztext/kjv/\n"),
            ("modules/texts/ztext/kjv/ot.bzs", "ot"),
        ],
    );
    let Upload::Sword(results) = library.install_upload(&src.join("kjv.zip"), Some("kjv.zip"), &[]).unwrap() else {
        panic!("not SWORD")
    };
    assert_eq!(outcomes(&results), [("KJV".into(), "installed")]);
    // a USFM Bible in one folder inside the zip, described by its books
    let genesis =
        "\\id GEN - Upload Test\n\\h Genesis\n\\c 1\n\\v 1 In the beginning God created the heaven and the earth.\n";
    zip_of(&src.join("engup_usfm.zip"), &[("engup/02-GENengup.usfm", genesis), ("engup/notes.txt", "x")]);
    let Upload::Usfm(result) =
        library.install_upload(&src.join("engup_usfm.zip"), Some("engup_usfm.zip"), &[]).unwrap()
    else {
        panic!("not USFM")
    };
    let (bible, from) = (*result).unwrap();
    assert_eq!((bible.name(), bible.title(), from), ("engup", "Upload Test", DescribedFrom::Books));
    assert_eq!(library.usfm_bibles().len(), 1);
    // neither: refused, nothing left behind
    zip_of(&src.join("other.zip"), &[("readme.txt", "x")]);
    let Upload::Usfm(result) = library.install_upload(&src.join("other.zip"), Some("other.zip"), &[]).unwrap() else {
        panic!()
    };
    assert!(result.is_err());
    let left: Vec<_> = fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left.len(), 2, "mods.d and modules: {left:?}");
}
