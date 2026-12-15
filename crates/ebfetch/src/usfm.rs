// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Sources of USFM Bibles (`Offers::Usfm`): a source's catalogue (laid out as eBible.org's `translations.csv`) and its
//! downloads (a zip for each Bible), installed into the library's USFM folder (`ebmodules::usfm`). Moved from the apps' code (Logos Hub's: the shared `EBUSFMTranslation`
//! and `EBUSFMCatalogueText`, iOS's `EBUSFMCatalogue`, Android's `EBible.kt`), so both apps have one implementation.

use std::fs;
use std::path::Path;

use ebmodules::{Library, UsfmBible, UsfmRecord};

use crate::fetch::FetchError;
use crate::installer::{Error, Installer, Progress};
use crate::sources::{Offers, Source};

/// RFC 4180 rows: commas between fields, quotes around a field that holds them (`""` is a quote); a byte-order mark is
/// dropped; a line ends at a line feed, a carriage return or both; an empty row is dropped.
pub fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut quote_seen = false;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let end_row = |row: &mut Vec<String>, field: &mut String, rows: &mut Vec<Vec<String>>| {
        row.push(std::mem::take(field));
        if !(row.len() == 1 && row[0].is_empty()) {
            rows.push(std::mem::take(row));
        }
        row.clear();
    };
    for c in text.chars() {
        if quoted {
            if quote_seen {
                quote_seen = false;
                if c == '"' {
                    field.push('"');
                    continue;
                }
                quoted = false;
                // the field has ended: the character is read as outside quotes, below
            } else if c == '"' {
                quote_seen = true;
                continue;
            } else {
                field.push(c);
                continue;
            }
        }
        match c {
            '"' => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\n' | '\r' => end_row(&mut row, &mut field, &mut rows),
            c => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// White space and line breaks as Swift's `CharacterSet.whitespacesAndNewlines` has them, which the apps trimmed with.
fn trim(value: &str) -> &str {
    value.trim_matches(|c: char| {
        c == '\t'
            || ('\n'..='\r').contains(&c)
            || c == '\u{85}'
            || c == '\u{2028}'
            || c == '\u{2029}'
            || is_space_separator(c)
    })
}

fn is_space_separator(c: char) -> bool {
    matches!(c, ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
}

/// The downloadable Bibles in eBible's CSV (a header row, then a row per translation), as the apps read it.
pub fn parse_catalogue(csv: &str, repository_id: Option<&str>) -> Vec<UsfmRecord> {
    let rows = csv_rows(csv);
    let Some(header) = rows.first() else { return Vec::new() };
    let column = |name: &str| header.iter().position(|h| h == name);
    let columns: Vec<(&str, Option<usize>)> = [
        "translationId",
        "downloadable",
        "title",
        "languageCode",
        "languageName",
        "languageNameInEnglish",
        "shortTitle",
        "description",
        "Copyright",
        "Redistributable",
        "UpdateDate",
        "OTbooks",
        "NTbooks",
        "DCbooks",
        "textDirection",
    ]
    .into_iter()
    .map(|n| (n, column(n)))
    .collect();
    let mut out = Vec::new();
    for row in &rows[1..] {
        let value = |name: &str| -> String {
            let index = columns.iter().find(|(n, _)| *n == name).and_then(|(_, i)| *i);
            index.and_then(|i| row.get(i)).map_or(String::new(), |v| trim(v).to_string())
        };
        let number = |name: &str| value(name).parse::<i64>().unwrap_or(0);
        let id = value("translationId");
        if id.is_empty() || value("downloadable") != "True" {
            continue;
        }
        let title = value("title");
        out.push(UsfmRecord {
            title: if title.is_empty() { id.clone() } else { title },
            language_code: value("languageCode"),
            language_name: value("languageName"),
            language_name_in_english: value("languageNameInEnglish"),
            short_title: value("shortTitle"),
            description: value("description"),
            copyright: value("Copyright"),
            redistributable: value("Redistributable") == "True",
            update_date: value("UpdateDate"),
            old_testament_books: number("OTbooks"),
            new_testament_books: number("NTbooks"),
            deuterocanon_books: number("DCbooks"),
            right_to_left: value("textDirection") == "rtl",
            chosen_versification: None,
            repository_id: repository_id.map(str::to_string),
            id,
        });
    }
    out
}

impl Installer {
    /// The source, when it is one of USFM Bibles.
    fn usfm_catalogue_url(source: &Source) -> Result<&str, Error> {
        match &source.offers {
            Offers::Usfm { catalogue, .. } => Ok(catalogue),
            Offers::Sword { .. } => Err(Error::WrongFormat(source.caption.clone())),
        }
    }

    /// A source's catalogue: the copy kept from the last download, or a fresh one when there is none, it lists
    /// nothing, or `refresh` is set. A fresh one is kept only when it lists something.
    pub fn usfm_catalogue(
        &self,
        source: &Source,
        refresh: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<UsfmRecord>, Error> {
        let url = Self::usfm_catalogue_url(source)?;
        let file = self.sources().catalogue_file(source);
        if !refresh {
            if let Ok(bytes) = fs::read(&file) {
                let kept = parse_catalogue(&String::from_utf8_lossy(&bytes), Some(&source.id));
                if !kept.is_empty() {
                    return Ok(kept);
                }
            }
        }
        let bytes = self.fetcher().fetch(url, &mut |_, _| {}, cancelled)?;
        let fresh = parse_catalogue(&String::from_utf8_lossy(&bytes), Some(&source.id));
        if fresh.is_empty() {
            return Err(Error::BadDownload("the catalogue lists no Bible".into()));
        }
        fs::create_dir_all(self.sources().folder())?;
        let temporary = file.with_extension("csv.new");
        fs::write(&temporary, &bytes)?;
        fs::rename(&temporary, &file)?;
        Ok(fresh)
    }

    /// The size of a Bible's download, when the server says (for the confirmation before installing).
    pub fn usfm_download_size(&self, source: &Source, id: &str) -> Option<u64> {
        self.fetcher().size(&source.download_url(id)?)
    }

    /// Downloads a Bible a source's catalogue offers and installs it into the library's USFM folder, with its
    /// record, in place of an earlier copy (`Library::install_usfm`); refused when the download holds no book of the
    /// Bible.
    pub fn install_usfm(
        &self,
        source: &Source,
        record: &UsfmRecord,
        library: &mut Library,
        progress: Progress,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<UsfmBible, Error> {
        let folder = library
            .usfm_folder()
            .ok_or_else(|| Error::Io(std::io::Error::new(std::io::ErrorKind::NotFound, "no USFM folder")))?
            .to_path_buf();
        let url = source.download_url(&record.id).ok_or_else(|| Error::WrongFormat(source.caption.clone()))?;
        let bytes = self.fetcher().fetch(&url, &mut |done, total| progress(done, total.unwrap_or(0)), cancelled)?;
        if cancelled() {
            return Err(Error::Fetch(FetchError::Cancelled));
        }
        let staging = folder.join(format!(".ebiblia-fetch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging)?;
        let result = install_zip(&bytes, &staging, record, source, library);
        let _ = fs::remove_dir_all(&staging);
        result
    }
}

fn install_zip(
    bytes: &[u8],
    staging: &Path,
    record: &UsfmRecord,
    source: &Source,
    library: &mut Library,
) -> Result<UsfmBible, Error> {
    let zip = staging.join("download.zip");
    fs::write(&zip, bytes)?;
    let unpacked = staging.join("unpacked");
    ebmodules::library::unzip(&zip, &unpacked).map_err(|e| Error::BadDownload(e.to_string()))?;
    let mut record = record.clone();
    record.repository_id.get_or_insert_with(|| source.id.clone());
    library.install_usfm(&unpacked, &record).map_err(|e| match e {
        ebmodules::UsfmError::Io(e) => Error::Io(e),
        e => Error::BadDownload(e.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows() {
        assert_eq!(
            csv_rows("\u{feff}a,\"b,c\",\"say \"\"hi\"\"\"\r\n\r\nd,,e\n\"x\ny\",z"),
            vec![vec!["a", "b,c", "say \"hi\""], vec!["d", "", "e"], vec!["x\ny", "z"]]
        );
        assert_eq!(csv_rows(""), Vec::<Vec<String>>::new());
    }

    #[test]
    fn catalogue() {
        let csv = "languageCode,translationId,languageName,languageNameInEnglish,dialect,homeDomain,title,description,Redistributable,Copyright,UpdateDate,publicationURL,OTbooks,OTchapters,OTverses,NTbooks,NTchapters,NTverses,DCbooks,DCchapters,DCverses,FCBHID,Certified,inScript,swordName,rodCode,textDirection,downloadable,font,shortTitle,PODISBN,script,sourceDate\n\
                   eng,eng-kjv2006,English,English,,ebible.org,King James Version,\"The KJV, with Apocrypha\",True,public domain,2024-01-01,,39,929,23145,27,260,7957,0,0,0,,True,,,,ltr,True,,KJV,,Latin,\n\
                   heb,hbo,עברית,Hebrew,,ebible.org,Westminster Leningrad Codex,x,False,c,2020-01-01,,39,929,23213,0,0,0,0,0,0,,False,,,,rtl,True,,WLC,,Hebrew,\n\
                   xyz,nodl,X,X,,,Not downloadable,,True,,,,1,1,1,0,0,0,0,0,0,,,,,,ltr,False,,,,,\n";
        let records = parse_catalogue(csv, Some("ebible-usfm"));
        assert_eq!(records.len(), 2);
        let kjv = &records[0];
        assert_eq!(
            (kjv.id.as_str(), kjv.title.as_str(), kjv.description.as_str()),
            ("eng-kjv2006", "King James Version", "The KJV, with Apocrypha")
        );
        assert_eq!(
            (kjv.old_testament_books, kjv.new_testament_books, kjv.redistributable, kjv.right_to_left),
            (39, 27, true, false)
        );
        assert_eq!(kjv.repository_id.as_deref(), Some("ebible-usfm"));
        assert!(records[1].right_to_left && !records[1].redistributable);
    }
}
