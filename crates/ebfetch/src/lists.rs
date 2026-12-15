// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The download lists: what a source offers, by kind and language, and a USFM catalogue by language. A language is one
//! group whatever code each conf or record writes it with ("de", "deu").

use std::collections::{BTreeMap, HashMap};

use ebmodules::{languages, Kind, UsfmRecord};

use crate::installer::Offered;

/// What is offered in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language<T> {
    /// As `ebmodules::languages::canonical` writes it ("de").
    pub code: String,
    /// In English; the code when nobody names it.
    pub name: String,
    /// In the language itself, when what is offered says.
    pub own_name: Option<String>,
    pub works: Vec<T>,
}

/// The order the kinds are shown in.
pub const KINDS: [Kind; 4] = [Kind::Bible, Kind::Commentary, Kind::Dictionary, Kind::Devotional];

/// A source's modules of each kind, by language, the languages by their English names and the modules in the order
/// given. The modules of no kind the apps show are left out, and those of SWORD's "Cults / Unorthodox / Questionable
/// Material"; a kind with no module too.
pub fn by_kind(offered: Vec<Offered>) -> Vec<(Kind, Vec<Language<Offered>>)> {
    let mut kinds: Vec<(Kind, BTreeMap<String, Vec<Offered>>)> = KINDS.map(|k| (k, BTreeMap::new())).into();
    for work in offered.into_iter().filter(|o| !o.module.is_questionable()) {
        if let Some((_, languages)) = kinds.iter_mut().find(|(kind, _)| work.module.is_kind(*kind)) {
            languages.entry(work.module.language_code()).or_default().push(work);
        }
    }
    kinds.retain(|(_, languages)| !languages.is_empty());
    let named = |(code, works): (String, Vec<Offered>)| {
        let name = languages::name(&code).unwrap_or_else(|| code.clone());
        Language { code, name, own_name: None, works }
    };
    kinds.into_iter().map(|(kind, languages)| (kind, sorted(languages.into_iter().map(named)))).collect()
}

/// A catalogue's Bibles by language, the languages by their English names and the Bibles by title. A language has the
/// names most of its records give it.
pub fn by_language(catalogue: Vec<UsfmRecord>) -> Vec<Language<UsfmRecord>> {
    let mut languages: BTreeMap<String, Vec<UsfmRecord>> = BTreeMap::new();
    for record in catalogue {
        languages.entry(languages::canonical(&record.language_code)).or_default().push(record);
    }
    sorted(languages.into_iter().map(|(code, mut works)| {
        let name = commonest(works.iter().map(|r| r.language_name_in_english.as_str()))
            .or_else(|| languages::name(&code))
            .unwrap_or_else(|| code.clone());
        let own_name = commonest(works.iter().map(|r| r.language_name.as_str()));
        works.sort_by_cached_key(|r| (r.title.to_lowercase(), r.id.clone()));
        Language { code, name, own_name, works }
    }))
}

fn sorted<T>(languages: impl Iterator<Item = Language<T>>) -> Vec<Language<T>> {
    let mut languages: Vec<Language<T>> = languages.collect();
    languages.sort_by_cached_key(|l| (l.name.to_lowercase(), l.code.clone()));
    languages
}

/// The text given most often, the first of those on a tie; the empty ones aside.
fn commonest<'a>(texts: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut counts: HashMap<&str, (usize, usize)> = HashMap::new();
    for (at, text) in texts.enumerate().filter(|(_, text)| !text.is_empty()) {
        counts.entry(text).or_insert((0, at)).0 += 1;
    }
    let best = counts.into_iter().max_by_key(|(_, (count, at))| (*count, std::cmp::Reverse(*at)));
    best.map(|(text, _)| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::installer::Status;
    use ebmodules::{Conf, Module};

    fn offered(name: &str, pairs: &[(&str, &str)]) -> Offered {
        let module = Module::from_conf(Conf::from_pairs(name, pairs.iter().copied())).unwrap();
        Offered { module, status: Status::New }
    }

    fn shown<T>(languages: &[Language<T>], work: impl Fn(&T) -> &str) -> Vec<String> {
        let works = |l: &Language<T>| l.works.iter().map(&work).collect::<Vec<_>>().join(" ");
        languages.iter().map(|l| format!("{} {}: {}", l.code, l.name, works(l))).collect()
    }

    #[test]
    fn modules_by_kind_and_language() {
        let lists = by_kind(vec![
            offered("ANone", &[("ModDrv", "zText")]),
            offered("BGerman", &[("ModDrv", "zText"), ("Lang", "deu")]),
            offered("CGerman", &[("ModDrv", "RawText"), ("Lang", "de")]),
            offered("DGlossary", &[("ModDrv", "zLD"), ("Lang", "en"), ("Category", "Glossaries")]),
            offered("EBook", &[("ModDrv", "RawGenBook"), ("Lang", "en")]),
            offered("FDaily", &[("ModDrv", "RawLD"), ("Lang", "en"), ("Category", "Daily Devotional")]),
            offered(
                "GOdd",
                &[("ModDrv", "zText"), ("Category", "Cults / Unorthodox / Questionable Material"), ("Lang", "en")],
            ),
            offered("HUnknown", &[("ModDrv", "zText"), ("Lang", "xyzzy")]),
        ]);
        let shown: Vec<_> = lists.iter().map(|(kind, l)| (*kind, shown(l, |o| o.module.name()))).collect();
        assert_eq!(
            shown,
            [
                (
                    Kind::Bible,
                    vec![
                        "en English: ANone".into(),
                        "de German: BGerman CGerman".into(),
                        "xyzzy xyzzy: HUnknown".into()
                    ]
                ),
                (Kind::Devotional, vec!["en English: FDaily".into()]),
            ]
        );
    }

    #[test]
    fn a_catalogue_by_language() {
        let csv = "translationId,downloadable,title,languageCode,languageName,languageNameInEnglish\n\
            b,True,zweite,deu,Deutsch,\"German, Standard\"\n\
            a,True,Erste,deu,Deutsch,German\n\
            c,True,Dritte,deu,,German\n\
            e,True,Aranese,oci,Aranés,Aranese\n\
            f,True,Unnamed,cop,,\n";
        let lists = by_language(crate::parse_catalogue(csv, Some("r")));
        assert_eq!(shown(&lists, |r| &r.id), ["oc Aranese: e", "cop Coptic: f", "de German: c a b"]);
        assert_eq!(lists[2].own_name.as_deref(), Some("Deutsch"));
        assert_eq!(lists[1].own_name, None);
    }
}
