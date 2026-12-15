// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A module's About page: its facts in the order the page shows them, as SwordKit 0.2.0's `aboutFields` gave them (Logos
//! Hub's Swift, here for both apps). Titles and feature names are the apps' localisation keys; the host localises them,
//! and names the language from its code. Entries written in RTF come as plain text (`rtf::plain`).

use crate::module::Module;
use crate::rtf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AboutText {
    /// Text as it is.
    Plain(String),
    /// Text that was RTF in the conf, as plain text.
    FromRtf(String),
    /// A language code ("en"), for the host to name.
    Language(String),
    /// The features the module declares: localisation keys, one line each.
    Features(Vec<&'static str>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutField {
    /// The title's localisation key ("AboutModuleName").
    pub title: &'static str,
    pub text: AboutText,
    /// The text starts a line of its own.
    pub block: bool,
}

/// The features a module can declare, each by the names that declare it, and its line's localisation key.
const FEATURES: [(&[&str], &str); 16] = [
    (&["Strongs", "StrongsNumbers"], "AboutModuleContainsStrongsNumbers"),
    (&["Morph"], "AboutModuleContainsMorphTags"),
    (&["Footnotes"], "AboutModuleContainsFootnotes"),
    (&["Headings"], "AboutModuleContainsHeadings"),
    (&["RedLetterWords"], "AboutModuleContainsRedLetterWords"),
    (&["GreekAccents"], "AboutModuleContainsGreekAccents"),
    (&["Scripref"], "AboutModuleContainsScriptref"),
    (&["Cantillation"], "AboutModuleContainsCantillation"),
    (&["HebrewPoints"], "AboutModuleContainsHebrewPoints"),
    (&["MorphSegmentation"], "AboutModuleContainsMorphSegmentation"),
    (&["GreekDef"], "AboutModuleContainsGreekDef"),
    (&["HebrewDef"], "AboutModuleContainsHebrewDef"),
    (&["GreekParse"], "AboutModuleContainsGreekParse"),
    (&["HebrewParse"], "AboutModuleContainsHebrewParse"),
    (&["DailyDevotion"], "AboutModuleContainsDailyDevotion"),
    (&["Images"], "AboutModuleContainsImages"),
];

/// The localisation keys of the features the module declares, in the page's order.
pub fn feature_titles(module: &Module) -> Vec<&'static str> {
    FEATURES.iter().filter(|(names, _)| names.iter().any(|n| module.has_feature(n))).map(|(_, title)| *title).collect()
}

/// The About page's fields. `current_version` is the version a source offers, for an installed module that has an update.
pub fn about_fields(module: &Module, current_version: Option<&str>) -> Vec<AboutField> {
    let conf = &module.conf;
    // an entry that has something in it
    let present = |key: &str| conf.get(key).map(str::trim).filter(|v| !v.is_empty());
    let plain = |title, text: &str| AboutField { title, text: AboutText::Plain(text.to_string()), block: false };
    let from_rtf = |title, text: &str, block| AboutField { title, text: AboutText::FromRtf(rtf::plain(text)), block };

    let mut fields =
        vec![plain("AboutModuleName", module.name()), plain("AboutModuleDescription", module.description())];
    if module.is_locked() {
        fields.push(plain("AboutModuleLocked", ""));
    }
    if let Some(lcsh) = conf.get("LCSH") {
        fields.push(AboutField { block: true, ..plain("AboutModuleLCSH", lcsh) });
    }
    fields.push(plain("AboutModuleType", module.sword_type()));
    fields.push(AboutField {
        title: "AboutModuleLang",
        text: AboutText::Language(module.language().unwrap_or("en").to_string()),
        block: false,
    });
    fields.push(plain("AboutModuleVersion", module.version().unwrap_or("")));
    if let Some(current) = current_version {
        fields.push(plain("AboutModuleCurrentVersion", current));
    }
    if let Some(date) = present("SwordVersionDate") {
        fields.push(plain("AboutModuleVersionDate", date));
    }
    if let Some(licence) = conf.get("DistributionLicense") {
        fields.push(plain("AboutModuleLicence", licence));
    }
    // the conf's copyright and licensing entries, each only when the conf has it
    if let Some(notes) = present("DistributionNotes") {
        fields.push(from_rtf("AboutModuleDistributionNotes", notes, true));
    }
    if let Some(copyright) = present("Copyright").or_else(|| present("ShortCopyright")) {
        fields.push(from_rtf("AboutModuleCopyright", copyright, false));
    }
    if let Some(holder) = present("CopyrightHolder") {
        fields.push(from_rtf("AboutModuleCopyrightHolder", holder, false));
    }
    if let Some(date) = present("CopyrightDate") {
        fields.push(plain("AboutModuleCopyrightDate", date));
    }
    if let Some(notes) = present("CopyrightNotes") {
        fields.push(from_rtf("AboutModuleCopyrightNotes", notes, true));
    }
    let contact: Vec<&str> =
        ["CopyrightContactName", "CopyrightContactAddress", "CopyrightContactEmail", "CopyrightContactNotes"]
            .into_iter()
            .filter_map(present)
            .collect();
    if !contact.is_empty() {
        fields.push(from_rtf("AboutModuleCopyrightContact", &contact.join("\\par "), true));
    }
    if let Some(source) = present("TextSource") {
        fields.push(from_rtf("AboutModuleTextSource", source, false));
    }
    let features = feature_titles(module);
    if !features.is_empty() {
        fields.push(AboutField { title: "AboutModuleFeaturesTitle", text: AboutText::Features(features), block: true });
    }
    fields.push(from_rtf("AboutModuleAboutText", conf.get("About").unwrap_or(""), true));
    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conf::Conf;

    #[test]
    fn the_fields_in_the_pages_order() {
        let conf = Conf::parse(
            "[KJV]\nModDrv=zText\nDescription=King James Version\nLang=en\nVersion=2.9\nSwordVersionDate=  \n\
             DistributionLicense=Public Domain\nShortCopyright=Crown \\par copyright\nCopyrightContactName=A\n\
             CopyrightContactEmail=a@b.c\nGlobalOptionFilter=OSISStrongs\nFeature=StrongsNumbers\n\
             GlobalOptionFilter=OSISFootnotes\nAbout=King James \\par Version\nCipherKey=\n",
        );
        let m = Module::from_conf(conf).unwrap();
        let fields = about_fields(&m, Some("3.0"));
        let titles: Vec<_> = fields.iter().map(|f| f.title).collect();
        assert_eq!(
            titles,
            [
                "AboutModuleName",
                "AboutModuleDescription",
                "AboutModuleLocked",
                "AboutModuleType",
                "AboutModuleLang",
                "AboutModuleVersion",
                "AboutModuleCurrentVersion",
                "AboutModuleLicence",
                "AboutModuleCopyright",
                "AboutModuleCopyrightContact",
                "AboutModuleFeaturesTitle",
                "AboutModuleAboutText",
            ]
        );
        assert_eq!(fields[8].text, AboutText::FromRtf("Crown\ncopyright".into()));
        assert_eq!(fields[9].text, AboutText::FromRtf("A\na@b.c".into()));
        assert_eq!(
            fields[10].text,
            AboutText::Features(vec!["AboutModuleContainsStrongsNumbers", "AboutModuleContainsFootnotes"])
        );
        assert_eq!(
            fields[11],
            AboutField {
                title: "AboutModuleAboutText",
                text: AboutText::FromRtf("King James\nVersion".into()),
                block: true
            }
        );
    }

    #[test]
    fn a_bare_module() {
        let m = Module::from_conf(Conf::from_pairs("X", [("ModDrv", "RawLD")])).unwrap();
        let fields = about_fields(&m, None);
        assert_eq!(fields.len(), 6);
        assert_eq!(fields[2].text, AboutText::Plain("Lexicons / Dictionaries".into()));
        assert_eq!(fields[3].text, AboutText::Language("en".into()));
        assert_eq!(fields[5].text, AboutText::FromRtf(String::new()));
    }
}
