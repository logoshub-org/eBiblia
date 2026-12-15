// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A module's facts from its conf: what SwordKit 0.2.0 gave the app (`swx_module_info`, `hasFeature`, `modules(of:)`),
//! and whether eBiblia reads it.

use std::path::{Path, PathBuf};

use crate::conf::Conf;

/// The SWORD drivers (`ModDrv`, case-insensitive). A conf with no driver, or one not here, is not a module (SWORD lists
/// neither).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Driver {
    ZText,
    ZText4,
    ZCom,
    ZCom4,
    RawText,
    RawText4,
    RawCom,
    RawCom4,
    HrefCom,
    RawFiles,
    RawLD,
    RawLD4,
    ZLD,
    RawGenBook,
}

impl Driver {
    pub fn parse(name: &str) -> Option<Driver> {
        Some(match name.to_ascii_lowercase().as_str() {
            "ztext" => Driver::ZText,
            "ztext4" => Driver::ZText4,
            "zcom" => Driver::ZCom,
            "zcom4" => Driver::ZCom4,
            "rawtext" => Driver::RawText,
            "rawtext4" => Driver::RawText4,
            "rawcom" => Driver::RawCom,
            "rawcom4" => Driver::RawCom4,
            "hrefcom" => Driver::HrefCom,
            "rawfiles" => Driver::RawFiles,
            "rawld" => Driver::RawLD,
            "rawld4" => Driver::RawLD4,
            "zld" => Driver::ZLD,
            "rawgenbook" => Driver::RawGenBook,
            _ => return None,
        })
    }

    /// The module's type, which follows from the driver alone (as SWORD's `getType` gives it).
    pub fn module_type(self) -> ModuleType {
        match self {
            Driver::ZText | Driver::ZText4 | Driver::RawText | Driver::RawText4 => ModuleType::Bible,
            Driver::ZCom | Driver::ZCom4 | Driver::RawCom | Driver::RawCom4 | Driver::HrefCom | Driver::RawFiles => {
                ModuleType::Commentary
            }
            Driver::RawLD | Driver::RawLD4 | Driver::ZLD => ModuleType::Dictionary,
            Driver::RawGenBook => ModuleType::GeneralBook,
        }
    }

    /// `DataPath` names the files' common path without extension (a dictionary, a general book), not a folder.
    pub fn data_path_is_prefix(self) -> bool {
        matches!(self, Driver::RawLD | Driver::RawLD4 | Driver::ZLD | Driver::RawGenBook)
    }

    fn compressed(self) -> bool {
        matches!(self, Driver::ZText | Driver::ZCom | Driver::ZLD | Driver::ZText4 | Driver::ZCom4)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleType {
    Bible,
    Commentary,
    Dictionary,
    GeneralBook,
}

impl ModuleType {
    /// SWORD's type string.
    pub fn sword_type(self) -> &'static str {
        match self {
            ModuleType::Bible => "Biblical Texts",
            ModuleType::Commentary => "Commentaries",
            ModuleType::Dictionary => "Lexicons / Dictionaries",
            ModuleType::GeneralBook => "Generic Books",
        }
    }
}

/// The kinds of module the app's lists show (SwordKit's `SwordModuleKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Bible,
    Commentary,
    /// A dictionary with no category of its own (not a glossary, devotional, essay or questionable one).
    Dictionary,
    /// A dictionary whose category is "Daily Devotional".
    Devotional,
}

/// The categories that take a dictionary out of the dictionaries' list.
const OTHER_CATEGORIES: [&str; 4] = ["Glossaries", "Daily Devotional", "Essays", QUESTIONABLE];

/// SWORD's category for what it offers with a warning.
const QUESTIONABLE: &str = "Cults / Unorthodox / Questionable Material";

/// The reading plans whose confs do not say they are one (`Feature=ReadingPlan`).
const READING_PLANS: [&str; 4] = ["BibleCompanion", "MCheyne", "OneYearRead", "CitireAnuala"];

/// The markups' prefixes of a `GlobalOptionFilter` that declares a feature ("OSISStrongs" declares "Strongs").
const FILTER_PREFIXES: [&str; 5] = ["GBF", "ThML", "UTF8", "OSIS", ""];

/// A module: one section of a conf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    pub conf: Conf,
    pub driver: Driver,
    /// The conf file it was read from, when it was read from one.
    pub conf_file: Option<PathBuf>,
}

impl Module {
    /// None when the conf is not a module: no driver, or one SWORD does not have.
    pub fn from_conf(conf: Conf) -> Option<Module> {
        let driver = Driver::parse(conf.get("ModDrv")?)?;
        Some(Module { conf, driver, conf_file: None })
    }

    pub fn name(&self) -> &str {
        &self.conf.name
    }

    pub fn module_type(&self) -> ModuleType {
        self.driver.module_type()
    }

    /// SWORD's type string ("Biblical Texts", "Commentaries", "Lexicons / Dictionaries", "Generic Books").
    pub fn sword_type(&self) -> &'static str {
        self.module_type().sword_type()
    }

    /// A Bible or commentary: its entries are keyed by verse.
    pub fn verse_keyed(&self) -> bool {
        matches!(self.module_type(), ModuleType::Bible | ModuleType::Commentary)
    }

    /// `Description`, "" when there is none.
    pub fn description(&self) -> &str {
        self.conf.get("Description").unwrap_or("")
    }

    /// What a row shows: the description, or the name when there is none.
    pub fn title(&self) -> &str {
        match self.description() {
            "" => self.name(),
            d => d,
        }
    }

    pub fn category(&self) -> Option<&str> {
        self.conf.get("Category")
    }

    /// `Lang`.
    pub fn language(&self) -> Option<&str> {
        self.conf.get("Lang")
    }

    /// The module's language, one code for each whatever `Lang` writes ("de" for "deu"); "en" when there is none.
    pub fn language_code(&self) -> String {
        match self.language() {
            None | Some("") => "en".to_string(),
            Some(lang) => crate::languages::canonical(lang),
        }
    }

    /// `InstallSize`, in bytes; None when there is none, or it is no number.
    pub fn install_size(&self) -> Option<u64> {
        self.conf.get("InstallSize")?.trim().parse().ok()
    }

    pub fn version(&self) -> Option<&str> {
        self.conf.get("Version")
    }

    /// `SourceType` ("OSIS", "ThML", "GBF", "TEI").
    pub fn source_type(&self) -> Option<&str> {
        self.conf.get("SourceType")
    }

    /// `Versification`, "KJV" when there is none or it is empty.
    pub fn versification(&self) -> &str {
        match self.conf.get("Versification") {
            None | Some("") => "KJV",
            Some(v) => v,
        }
    }

    /// `Direction=RtoL`.
    pub fn right_to_left(&self) -> bool {
        self.conf.get("Direction") == Some("RtoL")
    }

    /// `Encoding` is UTF-8 (or SCSU), in any case, as SWORD's `isUnicode`.
    pub fn unicode(&self) -> bool {
        self.conf.get("Encoding").is_some_and(|e| e.eq_ignore_ascii_case("UTF-8") || e.eq_ignore_ascii_case("SCSU"))
    }

    /// OSIS quotation marks are shown as the tick the module asks for: `OSISqToTick` is not "false".
    pub fn osis_q_to_tick(&self) -> bool {
        self.conf.get("OSISqToTick") != Some("false")
    }

    /// Whether the module declares a feature ("GreekDef", "StrongsNumbers", "Strongs", ...): a `Feature` entry, or a
    /// `GlobalOptionFilter` naming a filter for it in one of SWORD's markups ("OSISStrongs").
    pub fn has_feature(&self, feature: &str) -> bool {
        self.conf.all("Feature").contains(&feature)
            || self
                .conf
                .all("GlobalOptionFilter")
                .iter()
                .any(|f| FILTER_PREFIXES.iter().any(|p| f.strip_prefix(p) == Some(feature)))
    }

    /// `CipherKey`: None when the module is not enciphered, "" when it is locked (no key entered).
    pub fn cipher_key(&self) -> Option<&str> {
        self.conf.get("CipherKey")
    }

    /// Enciphered (the conf has a `CipherKey` entry).
    pub fn is_encrypted(&self) -> bool {
        self.cipher_key().is_some()
    }

    /// Enciphered and no key entered.
    pub fn is_locked(&self) -> bool {
        self.cipher_key() == Some("")
    }

    /// `Category=Utility`: SWORD keeps these apart and does not list them.
    pub fn is_utility(&self) -> bool {
        self.category() == Some("Utility")
    }

    /// Of SWORD's category "Cults / Unorthodox / Questionable Material".
    pub fn is_questionable(&self) -> bool {
        self.category() == Some(QUESTIONABLE)
    }

    /// A devotional whose entries are each a day's chapters to read: its conf says so (`Feature=ReadingPlan`), or it is
    /// one of the plans that do not say.
    pub fn is_reading_plan(&self) -> bool {
        self.conf.all("Feature").contains(&"ReadingPlan") || READING_PLANS.contains(&self.name())
    }

    /// Whether the module belongs in a list of `kind`.
    pub fn is_kind(&self, kind: Kind) -> bool {
        match kind {
            Kind::Bible => self.module_type() == ModuleType::Bible,
            Kind::Commentary => self.module_type() == ModuleType::Commentary,
            Kind::Dictionary => {
                self.module_type() == ModuleType::Dictionary
                    && !self.category().is_some_and(|c| OTHER_CATEGORIES.contains(&c))
            }
            Kind::Devotional => {
                self.module_type() == ModuleType::Dictionary && self.category() == Some("Daily Devotional")
            }
        }
    }

    /// The folder holding the module's files, relative to the library: `DataPath` for a Bible or commentary, the folder
    /// of its files' common path for a dictionary or general book. None when `DataPath` is missing or unsafe.
    pub fn data_folder(&self) -> Option<PathBuf> {
        let path = self.conf.data_path()?;
        let folder = if self.driver.data_path_is_prefix() {
            Path::new(path).parent()?.to_path_buf()
        } else {
            PathBuf::from(path.trim_end_matches(['/', '\\']))
        };
        let safe = folder.components().all(|c| matches!(c, std::path::Component::Normal(_)));
        (safe && folder.components().next().is_some()).then_some(folder)
    }

    /// Whether eBiblia reads the module (ebsword), and if not why (`docs/SWORD-FORMAT.md` §8). With `root`, the module's
    /// files under it are looked at too (a `v11n.xml` beside them).
    pub fn support(&self, root: Option<&Path>) -> Result<(), Refusal> {
        let refuse = |r: &str| Err(Refusal(r.to_string()));
        match self.driver {
            Driver::ZText
            | Driver::ZCom
            | Driver::RawText
            | Driver::RawCom
            | Driver::RawLD
            | Driver::RawLD4
            | Driver::ZLD => {}
            Driver::RawGenBook => return refuse("general books are not read"),
            Driver::ZText4 | Driver::ZCom4 | Driver::RawText4 | Driver::RawCom4 => {
                return refuse("modules with wide index records (zText4, zCom4, RawText4, RawCom4) are not read")
            }
            Driver::RawFiles | Driver::HrefCom => return refuse("RawFiles and HREFCom modules are not read"),
        }
        if self.driver.compressed() {
            match self.conf.get("CompressType").map(str::to_ascii_uppercase).as_deref() {
                Some("ZIP" | "BZIP2" | "XZ") => {}
                None | Some("LZSS") => return refuse("LZSS compression is not read"),
                Some(_) => return refuse("an unknown compression"),
            }
        }
        match self.conf.get("Encoding") {
            None => {}
            Some(e) if e.eq_ignore_ascii_case("UTF-8") || e.eq_ignore_ascii_case("Latin-1") => {}
            Some(_) => return refuse("the encoding is not read (only UTF-8 and Latin-1)"),
        }
        let Some(folder) = self.data_folder() else { return refuse("no usable DataPath") };
        if let Some(root) = root {
            if root.join(&folder).join("v11n.xml").exists() {
                return refuse("modules with their own versification (v11n.xml) are not read");
            }
        }
        Ok(())
    }
}

/// Why a module is not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal(pub String);

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(pairs: &[(&str, &str)]) -> Module {
        Module::from_conf(Conf::from_pairs("M", pairs.iter().copied())).unwrap()
    }

    #[test]
    fn not_a_module_without_a_known_driver() {
        assert!(Module::from_conf(Conf::from_pairs("M", [("Description", "d")])).is_none());
        assert!(Module::from_conf(Conf::from_pairs("M", [("ModDrv", "Foo")])).is_none());
        assert_eq!(module(&[("ModDrv", "ztext")]).driver, Driver::ZText);
    }

    #[test]
    fn types_follow_the_driver() {
        assert_eq!(module(&[("ModDrv", "RawFiles")]).sword_type(), "Commentaries");
        assert_eq!(module(&[("ModDrv", "RawGenBook")]).sword_type(), "Generic Books");
        assert!(!module(&[("ModDrv", "zLD")]).verse_keyed());
        assert!(module(&[("ModDrv", "RawCom4")]).verse_keyed());
    }

    #[test]
    fn facts_and_their_defaults() {
        let m = module(&[("ModDrv", "zText")]);
        assert_eq!((m.versification(), m.title(), m.description()), ("KJV", "M", ""));
        assert!(!m.unicode() && !m.right_to_left() && m.osis_q_to_tick() && !m.is_encrypted());
        let m = module(&[
            ("ModDrv", "zText"),
            ("Versification", "NRSV"),
            ("Description", "A Bible"),
            ("Encoding", "utf-8"),
            ("Direction", "RtoL"),
            ("OSISqToTick", "false"),
            ("CipherKey", ""),
        ]);
        assert_eq!((m.versification(), m.title()), ("NRSV", "A Bible"));
        assert!(m.unicode() && m.right_to_left() && !m.osis_q_to_tick() && m.is_locked());
        assert!(module(&[("ModDrv", "zText"), ("Encoding", "SCSU")]).unicode());
    }

    #[test]
    fn language_size_and_reading_plans() {
        let m = module(&[("ModDrv", "zLD"), ("Lang", "deu"), ("InstallSize", "1234"), ("Feature", "ReadingPlan")]);
        assert_eq!((m.language_code().as_str(), m.install_size(), m.is_reading_plan()), ("de", Some(1234), true));
        let m = module(&[("ModDrv", "zLD"), ("InstallSize", "2MB"), ("Feature", "DailyDevotion")]);
        assert_eq!((m.language_code().as_str(), m.install_size(), m.is_reading_plan()), ("en", None, false));
        let plan = Module::from_conf(Conf::from_pairs("MCheyne", [("ModDrv", "RawLD")])).unwrap();
        assert!(plan.is_reading_plan());
    }

    #[test]
    fn features_from_feature_entries_and_filters() {
        let m = module(&[
            ("ModDrv", "zText"),
            ("Feature", "GreekDef"),
            ("GlobalOptionFilter", "OSISStrongs"),
            ("GlobalOptionFilter", "ThMLFootnotes"),
            ("GlobalOptionFilter", "Headings"),
        ]);
        assert!(m.has_feature("GreekDef") && m.has_feature("Strongs") && m.has_feature("Footnotes"));
        assert!(m.has_feature("Headings"));
        assert!(!m.has_feature("StrongsNumbers") && !m.has_feature("OSIS"));
    }

    #[test]
    fn kinds() {
        let dict = module(&[("ModDrv", "RawLD")]);
        let devotional = module(&[("ModDrv", "zLD"), ("Category", "Daily Devotional")]);
        let glossary = module(&[("ModDrv", "RawLD4"), ("Category", "Glossaries")]);
        assert!(dict.is_kind(Kind::Dictionary) && !dict.is_kind(Kind::Devotional));
        assert!(devotional.is_kind(Kind::Devotional) && !devotional.is_kind(Kind::Dictionary));
        assert!(!glossary.is_kind(Kind::Dictionary) && !glossary.is_kind(Kind::Devotional));
        assert!(module(&[("ModDrv", "RawText")]).is_kind(Kind::Bible));
    }

    #[test]
    fn data_folders() {
        let m = module(&[("ModDrv", "zText"), ("DataPath", "./modules/texts/ztext/kjv/")]);
        assert_eq!(m.data_folder(), Some(PathBuf::from("modules/texts/ztext/kjv")));
        let m = module(&[("ModDrv", "RawLD4"), ("DataPath", "./modules/lexdict/rawld4/sg/sg")]);
        assert_eq!(m.data_folder(), Some(PathBuf::from("modules/lexdict/rawld4/sg")));
        assert_eq!(module(&[("ModDrv", "zLD"), ("DataPath", "./x")]).data_folder(), None);
        assert_eq!(module(&[("ModDrv", "zText"), ("DataPath", "./")]).data_folder(), None);
        assert_eq!(module(&[("ModDrv", "zText"), ("DataPath", "./a/../../b/")]).data_folder(), None);
    }

    #[test]
    fn what_is_read() {
        let ok = |p: &[(&str, &str)]| module(p).support(None).is_ok();
        let path = ("DataPath", "./modules/texts/ztext/m/");
        assert!(ok(&[("ModDrv", "zText"), ("CompressType", "zip"), path]));
        assert!(ok(&[("ModDrv", "RawText"), path]));
        assert!(!ok(&[("ModDrv", "zText"), path]), "no CompressType is LZSS");
        assert!(!ok(&[("ModDrv", "zText"), ("CompressType", "LZSS"), path]));
        assert!(!ok(&[("ModDrv", "RawGenBook"), path]));
        assert!(!ok(&[("ModDrv", "zText4"), ("CompressType", "ZIP"), path]));
        assert!(!ok(&[("ModDrv", "RawText"), ("Encoding", "UTF-16"), path]));
        assert!(!ok(&[("ModDrv", "RawText")]), "no DataPath");
    }
}
