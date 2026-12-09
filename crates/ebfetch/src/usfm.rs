// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! Repositories of USFM Bibles that are not SWORD sources (eBible.org): the apps' list of them (`Repositories.json`),
//! a repository's catalogue (eBible's `translations.csv`), and its downloads (`<id>_usfm.zip`), installed into the
//! library's USFM folder (`ebmodules::usfm`). Moved from the apps' code (Logos Hub's: the shared `EBUSFMTranslation`
//! and `EBUSFMCatalogueText`, iOS's `EBUSFMCatalogue`, Android's `EBible.kt`), so both apps have one implementation.

use std::fs;
use std::path::Path;

use ebmodules::{Library, UsfmBible, UsfmRecord};
use serde::{Deserialize, Serialize};

use crate::fetch::FetchError;
use crate::installer::{Error, Installer, Progress};

/// A repository of Bibles that is not a SWORD source: where its catalogue is, and how to make the address of a download
/// and of a Bible's page from its id (the apps' `EBRepository`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsfmRepository {
    pub id: String,
    /// The name shown on the download screens.
    pub caption: String,
    pub format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// The list of what the repository offers.
    pub catalogue: String,
    /// The address of one download; `{id}` is the Bible's id.
    pub download: String,
    /// The address of a page about one Bible, if the repository has one; `{id}` is the Bible's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
}

impl UsfmRepository {
    pub fn download_url(&self, id: &str) -> String {
        self.download.replace("{id}", id)
    }

    /// The page about one Bible: the repository's page for it, or else its home page.
    pub fn details_url(&self, id: &str) -> Option<String> {
        self.details.as_ref().map(|d| d.replace("{id}", id)).or_else(|| self.homepage.clone())
    }
}

/// The formats the apps read: a repository in another is left out.
pub const SUPPORTED_FORMATS: [&str; 1] = ["usfm"];

/// The repositories in the apps' `Repositories.json` (`{"version": 1, "repositories": [...]}`): one in a format the
/// apps cannot read, or with an id used before, is left out; a file of another version gives none.
pub fn parse_repositories(json: &[u8]) -> Vec<UsfmRepository> {
    #[derive(Deserialize)]
    struct File {
        version: i64,
        repositories: Vec<UsfmRepository>,
    }
    let Ok(file) = serde_json::from_slice::<File>(json) else { return Vec::new() };
    if file.version != 1 {
        return Vec::new();
    }
    let mut kept: Vec<UsfmRepository> = Vec::new();
    for r in file.repositories {
        if SUPPORTED_FORMATS.contains(&r.format.as_str()) && !kept.iter().any(|k| k.id == r.id) {
            kept.push(r);
        }
    }
    kept
}

/// The apps' list as they ship it (`iOS/Features/Downloads/Repositories.json`, 2026-12-02): eBible.org.
pub fn default_repositories() -> Vec<UsfmRepository> {
    vec![UsfmRepository {
        id: "ebible-usfm".into(),
        caption: "eBible.org".into(),
        format: "usfm".into(),
        homepage: Some("https://ebible.org/".into()),
        catalogue: "https://ebible.org/Scriptures/translations.csv".into(),
        download: "https://ebible.org/Scriptures/{id}_usfm.zip".into(),
        details: Some("https://ebible.org/Scriptures/details.php?id={id}".into()),
    }]
}

/// The repository of that id; with none (a Bible installed before the id was recorded), the first USFM one.
pub fn repository<'a>(id: Option<&str>, list: &'a [UsfmRepository]) -> Option<&'a UsfmRepository> {
    list.iter().find(|r| Some(r.id.as_str()) == id).or_else(|| list.iter().find(|r| r.format == "usfm"))
}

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
    fn catalogue_file(&self, repository: &UsfmRepository) -> std::path::PathBuf {
        let safe: String = repository
            .id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' })
            .collect();
        self.sources().folder().join(format!("catalogue-{safe}.csv"))
    }

    /// A repository's catalogue: the copy kept from the last download, or a fresh one when there is none, it lists
    /// nothing, or `refresh` is set. A fresh one is kept only when it lists something.
    pub fn usfm_catalogue(
        &self,
        repository: &UsfmRepository,
        refresh: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<UsfmRecord>, Error> {
        let file = self.catalogue_file(repository);
        if !refresh {
            if let Ok(bytes) = fs::read(&file) {
                let kept = parse_catalogue(&String::from_utf8_lossy(&bytes), Some(&repository.id));
                if !kept.is_empty() {
                    return Ok(kept);
                }
            }
        }
        let bytes = self.fetcher().fetch(&repository.catalogue, &mut |_, _| {}, cancelled)?;
        let fresh = parse_catalogue(&String::from_utf8_lossy(&bytes), Some(&repository.id));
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
    pub fn usfm_download_size(&self, repository: &UsfmRepository, id: &str) -> Option<u64> {
        self.fetcher().size(&repository.download_url(id))
    }

    /// Downloads a Bible a repository's catalogue offers and installs it into the library's USFM folder, with its
    /// record, in place of an earlier copy (`Library::install_usfm`); refused when the download holds no book of the
    /// Bible.
    pub fn install_usfm(
        &self,
        repository: &UsfmRepository,
        record: &UsfmRecord,
        library: &mut Library,
        progress: Progress,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<UsfmBible, Error> {
        let folder = library
            .usfm_folder()
            .ok_or_else(|| Error::Io(std::io::Error::new(std::io::ErrorKind::NotFound, "no USFM folder")))?
            .to_path_buf();
        let url = repository.download_url(&record.id);
        let bytes = self.fetcher().fetch(&url, &mut |done, total| progress(done, total.unwrap_or(0)), cancelled)?;
        if cancelled() {
            return Err(Error::Fetch(FetchError::Cancelled));
        }
        let staging = folder.join(format!(".ebiblia-fetch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging)?;
        let result = install_zip(&bytes, &staging, record, repository, library);
        let _ = fs::remove_dir_all(&staging);
        result
    }
}

fn install_zip(
    bytes: &[u8],
    staging: &Path,
    record: &UsfmRecord,
    repository: &UsfmRepository,
    library: &mut Library,
) -> Result<UsfmBible, Error> {
    let zip = staging.join("download.zip");
    fs::write(&zip, bytes)?;
    let unpacked = staging.join("unpacked");
    ebmodules::library::unzip(&zip, &unpacked).map_err(|e| Error::BadDownload(e.to_string()))?;
    let mut record = record.clone();
    record.repository_id.get_or_insert_with(|| repository.id.clone());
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

    #[test]
    fn repositories() {
        let json = br#"{"version":1,"repositories":[
            {"id":"ebible-usfm","caption":"eBible.org","format":"usfm","homepage":"https://ebible.org/","catalogue":"https://ebible.org/Scriptures/translations.csv","download":"https://ebible.org/Scriptures/{id}_usfm.zip","details":"https://ebible.org/Scriptures/details.php?id={id}"},
            {"id":"ebible-usfm","caption":"again","format":"usfm","catalogue":"c","download":"d"},
            {"id":"osis","caption":"other","format":"osis","catalogue":"c","download":"d"}]}"#;
        let list = parse_repositories(json);
        assert_eq!(list, default_repositories());
        assert_eq!(list[0].download_url("eng-kjv2006"), "https://ebible.org/Scriptures/eng-kjv2006_usfm.zip");
        assert_eq!(list[0].details_url("x").unwrap(), "https://ebible.org/Scriptures/details.php?id=x");
        assert!(parse_repositories(br#"{"version":2,"repositories":[]}"#).is_empty());
        assert_eq!(repository(None, &list).unwrap().id, "ebible-usfm");
    }
}
