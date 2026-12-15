// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Study: the lexicon that explains a Strong's number or a morphology code, what a dictionary's keys are shown as and
//! stand for, and the chapters a reference, or a day of a reading plan, sends the reader to.

use ebmodules::{Module, ModuleType};
use ebtext::model::{Attribute, Language, MorphologyCode, Scheme, StrongsNumber};
use ebtext::{entry_text, unicode, Presentation, Profile, ScriptureText};
use ebversification::chapters::{chapters_in, Step};
use ebversification::{display_name, Locale, WorkBook};
use serde_json::{json, Value};
use std::ffi::c_char;

use crate::library::EbLibrary;
use crate::read::{facts, reader_failure, Reader};
use crate::versification::{locale, with_books};
use crate::{answer, handle, json_arg, lock, optional_text, text, EbBuffer, Failure, EB_ERR_UNSUPPORTED};

/// What a token asks a lexicon for.
struct Wanted {
    /// As it is shown: "H7225", "N-NSF".
    title: String,
    /// The feature of the modules that explain it ("GreekDef"); None when no module does.
    feature: Option<&'static str>,
    /// The keys to look for, the first preferred first.
    keys: Vec<String>,
}

impl Wanted {
    /// A token as a text's word carries it: "strong:H7225", "G3056", "robinson:N-NSF". None for an empty one. Bare digits
    /// are a Greek number, as ThML means them.
    fn read(token: &str) -> Option<Wanted> {
        if let Some(number) = StrongsNumber::parse(token) {
            let (letter, feature) = match number.language {
                Some(Language::Hebrew) => ('H', "HebrewDef"),
                _ => ('G', "GreekDef"),
            };
            let digits = format!("{}{}", number.number, number.suffix.as_deref().unwrap_or(""));
            let title = format!("{letter}{digits}");
            // as a lexicon may key it: "H7225", with zeros "G0026", or the digits alone, which SWORD pads itself
            let padded = format!("{letter}{:04}{}", number.number, number.suffix.as_deref().unwrap_or(""));
            let mut keys = vec![title.clone(), padded, digits];
            keys.dedup();
            return Some(Wanted { title, feature: Some(feature), keys });
        }
        let code = MorphologyCode::parse(token).filter(|code| !code.code.is_empty())?;
        let feature = match code.scheme {
            Scheme::StrongsMorph | Scheme::UnfoldingWord => None,
            Scheme::Oshm => Some("HebrewParse"),
            Scheme::Robinson | Scheme::Packard | Scheme::Other(_) => Some("GreekParse"),
        };
        // Strong's tense numbers as they are written: "TH8799"
        let title = match (&code.scheme, &code.language) {
            (Scheme::StrongsMorph, Some(language)) => format!("T{language}{}", code.code),
            _ => code.code.clone(),
        };
        Some(Wanted { title, feature, keys: vec![code.code] })
    }
}

/// Runs `read` on a dictionary's open reader.
fn with_dictionary<T>(
    library: &EbLibrary,
    name: &str,
    read: impl FnOnce(&mut ebsword::LexModule) -> Result<T, ebsword::Error>,
) -> Result<T, Failure> {
    let opened = library.reader(name)?;
    let mut opened = lock(&opened);
    match &mut opened.reader {
        Reader::Lex(reader) => read(reader).map_err(reader_failure),
        Reader::Verses(_) => Err(Failure::new(EB_ERR_UNSUPPORTED, format!("{name} is not a dictionary"))),
    }
}

/// An entry as the study pages show it, with nothing optional.
fn shown_entry(library: &EbLibrary, module: &Module, key: &str) -> Result<Option<ScriptureText>, Failure> {
    let entry = with_dictionary(library, module.name(), |reader| reader.entry(key))?;
    let shown = Presentation::default();
    Ok(entry.map(|e| entry_text(&e.text, module.name(), facts(module), Profile::Dictionary, &shown)))
}

/// The installed lexicon that explains a Strong's number or a morphology code (`token`, as a text's word carries it:
/// "strong:H7225", "robinson:N-NSF"), to be read with `eb_library_entry_text`: `{"title", "feature", "modules", "module",
/// "key"}`. `title` is what is asked for as it is shown ("H7225", "N-NSF"; bare digits are Greek). `feature` is what the
/// module that explains it declares ("GreekDef", "HebrewDef", "GreekParse", "HebrewParse"), null when there is no such
/// kind of module (Strong's tense numbers). `modules` are the installed ones looked in: the `preferred` (a JSON array of
/// names; or null), then every other that declares the feature, by name; empty when there is none to look in. `module` and
/// `key` are the first that has it and its key there, both null when none has. Null for a token that is neither.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `token` a C string, `preferred` null or one; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_lexicon(
    library: *const EbLibrary,
    token: *const c_char,
    preferred: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let token = text(token, "token")?;
        let preferred: Vec<String> = if preferred.is_null() { Vec::new() } else { json_arg(preferred, "modules")? };
        Ok(find_lexicon(library, token, &preferred).map_or(Value::Null, |found| {
            json!({
                "title": found.title, "feature": found.feature, "modules": found.modules, "module": found.module,
                "key": found.key,
            })
        }))
    })
}

/// What `eb_library_lexicon` finds.
pub(crate) struct FoundLexicon {
    pub(crate) title: String,
    pub(crate) feature: Option<&'static str>,
    pub(crate) modules: Vec<String>,
    pub(crate) module: Option<String>,
    pub(crate) key: Option<String>,
}

/// The installed lexicon that explains a token, as `eb_library_lexicon` gives it; None for a token that is neither a
/// Strong's number nor a morphology code.
pub(crate) fn find_lexicon(library: &EbLibrary, token: &str, preferred: &[String]) -> Option<FoundLexicon> {
    let wanted = Wanted::read(token)?;
    let modules = wanted.feature.map_or(Vec::new(), |feature| lexicons(library, preferred, feature));
    let mut looked_in: Vec<String> = Vec::new();
    let mut found = None;
    for module in modules {
        // the first key the module has; one that cannot be read (locked, damaged) is passed over
        let Ok(key) = with_dictionary(library, &module, |reader| {
            for key in &wanted.keys {
                if let Some(entry) = reader.entry(key)? {
                    return Ok(Some(entry.key));
                }
            }
            Ok(None)
        }) else {
            continue;
        };
        looked_in.push(module.clone());
        if let Some(key) = key {
            found = Some((module, key));
            break;
        }
    }
    let (module, key) = found.unzip();
    Some(FoundLexicon { title: wanted.title, feature: wanted.feature, modules: looked_in, module, key })
}

/// The installed dictionaries to look in for what modules of a feature explain: the preferred, then the rest by name.
fn lexicons(library: &EbLibrary, preferred: &[String], feature: &str) -> Vec<String> {
    let current = library.current();
    let dictionary = |m: &Module| m.module_type() == ModuleType::Dictionary;
    let mut names: Vec<String> = Vec::new();
    for name in preferred.iter().filter_map(|name| current.module(name)).filter(|m| dictionary(m)).map(Module::name) {
        if !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    for module in current.all().into_iter().filter(|m| dictionary(m) && m.has_feature(feature)) {
        if !names.iter().any(|n| n == module.name()) {
            names.push(module.name().to_string());
        }
    }
    names
}

/// What a dictionary's key stands for, to show beside it in a list of keys: for a Strong's number ("03588") the word it
/// numbers; for a code in a module that explains morphology codes the first line of what it says of it ("Noun,
/// Nominative, Singular, Feminine"), whole. Null for any other key, which says what it is, and when the entry does not.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `key` C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_key_meaning(
    library: *const EbLibrary,
    name: *const c_char,
    key: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let (name, key) = (text(name, "module name")?, text(key, "key")?);
        let module = library.module(name)?;
        let number = StrongsNumber::parse(key).is_some();
        if !number && !explains_codes(&module) {
            return Ok(Value::Null);
        }
        let shown = shown_entry(library, &module, key)?;
        let shown = shown.ok_or_else(|| Failure::not_found(format!("no entry {key}")))?;
        Ok(json!(meaning(&shown.text, number).filter(|meaning| *meaning != key)))
    })
}

fn explains_codes(module: &Module) -> bool {
    module.has_feature("GreekParse") || module.has_feature("HebrewParse")
}

fn meaning(entry: &str, number: bool) -> Option<&str> {
    let mut lines = entry.split(['\n', '\r']).map(str::trim).filter(|line| !line.is_empty());
    let first = lines.next()?;
    if !number {
        return Some(first);
    }
    // "3588 ὁ ...": the word after the number, or on the next line when the number stands alone
    let after = after_number(first);
    after.split_whitespace().next().or_else(|| lines.next()?.split_whitespace().next())
}

/// What follows a Strong's number a line begins with ("G3588", "1234a"), or the line.
fn after_number(line: &str) -> &str {
    let digits = line.strip_prefix(['G', 'H']).unwrap_or(line);
    let rest = digits.trim_start_matches(|c: char| c.is_ascii_digit());
    if rest.len() == digits.len() {
        return line;
    }
    match rest.strip_prefix(|c: char| c.is_ascii_lowercase()) {
        Some(after) if after.is_empty() || after.starts_with(char::is_whitespace) => after,
        _ => rest,
    }
}

/// A dictionary's keys as they are shown: SWORD's are in capitals ("AARON"), and words are written as words ("Aaron"). Left
/// as they are: a key with a digit, a module's codes ("N-NSF"), and those of a module that keeps its keys' case.
pub(crate) fn shown_keys(module: &Module, keys: Vec<String>) -> Vec<String> {
    if explains_codes(module) || module.conf.get("CaseSensitiveKeys") == Some("true") {
        return keys;
    }
    keys.into_iter().map(|key| if is_capitals(&key) { capitalised(&key) } else { key }).collect()
}

fn is_capitals(key: &str) -> bool {
    !key.chars().any(|c| c.is_lowercase() || c.is_numeric())
}

/// Whether a character ends a word: an apostrophe is in one ("AARON'S").
fn ends_word(c: char) -> bool {
    let v = c as u32;
    !matches!(c, '\'' | '’') && (c.is_whitespace() || unicode::is_punctuation(v) || unicode::is_symbol(v))
}

/// Each word's first letter as it is and the rest small: "Beth-Horon", "Aaron's", "Ἀγάπη".
fn capitalised(key: &str) -> String {
    let mut shown = String::with_capacity(key.len());
    let mut rest = key;
    while let Some(first) = rest.chars().next() {
        let length = if first.is_alphabetic() { rest.find(ends_word).unwrap_or(rest.len()) } else { first.len_utf8() };
        shown.push(first);
        // the whole word made small at once, for the sigma that ends it
        let small = rest[..length].to_lowercase();
        let small_first = first.to_lowercase().map(char::len_utf8).sum::<usize>();
        if first.is_alphabetic() {
            shown.push_str(&small[small_first..]);
        }
        rest = &rest[length..];
    }
    shown
}

/// A chapter of a work as JSON: `{"book" (OSIS), "chapter", "lastVerse", "text", "englishText"}`, the last two its
/// reference in the locale and in English.
pub(crate) fn chapter_json(books: &[WorkBook], found: &Step, locale: &Locale) -> Value {
    let book = &books[found.book];
    let written = |name| format!("{} {}", display_name(name), found.chapter);
    json!({
        "book": book.osis,
        "chapter": found.chapter,
        "lastVerse": found.last_verse,
        "text": written(locale.translate(book.name)),
        "englishText": written(book.name),
    })
}

/// The chapters of a Bible or commentary a reference names ("Genesis 4-7", "Ps 1; 3:2"), each once, in the order it names
/// them: an array of chapters as `eb_library_step` gives one. The reference is read as `eb_library_passage` reads it.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `reference` C strings, `locale_name` null or a C string;
/// `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_chapters(
    library: *const EbLibrary,
    name: *const c_char,
    reference: *const c_char,
    locale_name: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let (name, reference) = (text(name, "module name")?, text(reference, "reference")?);
        chapters(library, name, &[reference.to_string()], locale(optional_text(locale_name, "locale")?))
    })
}

/// The chapters of a Bible (`bible`) the entry of a reading plan (`name`) for a day (`key`, "11.10") sends the reader to:
/// those its links name, each once, in their order, as `eb_library_chapters` gives them; empty for an entry that names
/// none.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name`, `key` and `bible` C strings, `locale_name` null or a C string;
/// `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_reading(
    library: *const EbLibrary,
    name: *const c_char,
    key: *const c_char,
    bible: *const c_char,
    locale_name: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let (name, key, bible) = (text(name, "module name")?, text(key, "key")?, text(bible, "Bible")?);
        let locale = locale(optional_text(locale_name, "locale")?);
        let module = library.module(name)?;
        let entry = shown_entry(library, &module, key)?;
        let entry = entry.ok_or_else(|| Failure::not_found(format!("no entry {key}")))?;
        let links = entry.spans.iter().filter_map(|span| match &span.attribute {
            Attribute::Link(target) => linked_reference(target).map(str::to_string),
            _ => None,
        });
        chapters(library, bible, &links.collect::<Vec<_>>(), locale)
    })
}

/// The chapters the references name, each once.
fn chapters(library: &EbLibrary, name: &str, references: &[String], locale: &Locale) -> Result<Value, Failure> {
    with_books(library, name, |books| {
        let mut found: Vec<Step> = Vec::new();
        for step in references.iter().flat_map(|reference| chapters_in(books, reference, locale)) {
            if !found.contains(&step) {
                found.push(step);
            }
        }
        Ok(Value::Array(found.iter().map(|step| chapter_json(books, step, locale)).collect()))
    })
}

/// The reference a link names ("passage:Genesis 4-7", "osis:Gen.4-Gen.7", "osis:Bible:Gen.4"), without its scheme and
/// work; None for another link.
fn linked_reference(target: &str) -> Option<&str> {
    let reference = match target.strip_prefix("passage:") {
        Some(reference) => reference,
        None => {
            let osis = target.strip_prefix("osis:")?;
            // a work's name is letters ("Bible", "KJV"); what comes before another colon is a verse
            match osis.split_once(':') {
                Some((work, reference)) if work.chars().all(char::is_alphabetic) => reference,
                _ => osis,
            }
        }
    };
    (!reference.is_empty()).then_some(reference)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ebmodules::Conf;

    #[test]
    fn what_a_token_asks_for() {
        for (token, title, feature, keys) in [
            ("strong:H07225", "H7225", Some("HebrewDef"), "H7225 7225"),
            ("strong:G3056", "G3056", Some("GreekDef"), "G3056 3056"),
            ("3056", "G3056", Some("GreekDef"), "G3056 3056"),
            ("G26", "G26", Some("GreekDef"), "G26 G0026 26"),
            ("H1234a", "H1234a", Some("HebrewDef"), "H1234a 1234a"),
            ("robinson:N-NSF", "N-NSF", Some("GreekParse"), "N-NSF"),
            ("N-NSF", "N-NSF", Some("GreekParse"), "N-NSF"),
            ("oshm:HR/Ncfsa", "HR/Ncfsa", Some("HebrewParse"), "HR/Ncfsa"),
            ("strongMorph:TH8799", "TH8799", None, "8799"),
        ] {
            let wanted = Wanted::read(token).unwrap();
            assert_eq!((wanted.title.as_str(), wanted.feature, wanted.keys.join(" ").as_str()), (title, feature, keys));
        }
        assert!(Wanted::read("").is_none());
        assert!(Wanted::read("robinson:").is_none());
    }

    #[test]
    fn what_a_key_stands_for() {
        for (entry, word) in [
            ("3588 ὁ the definite article", Some("ὁ")),
            ("5315\nנֶפֶשׁ\n[nephesh]", Some("נֶפֶשׁ")),
            ("G26 ἀγάπη", Some("ἀγάπη")),
            ("1234a word", Some("word")),
            ("3588ὁ", Some("ὁ")),
            ("Greek word", Some("Greek")),
            ("\n  \n", None),
            ("5315", None),
        ] {
            assert_eq!(meaning(entry, true), word, "{entry}");
        }
        assert_eq!(meaning("\n Hebrew: Verb \nmore", false), Some("Hebrew: Verb"));
    }

    #[test]
    fn keys_as_they_are_shown() {
        let module = |pairs: &[(&str, &str)]| Module::from_conf(Conf::from_pairs("M", pairs.iter().copied())).unwrap();
        let words = module(&[("ModDrv", "zLD")]);
        for (key, shown) in [
            ("AARON", "Aaron"),
            ("ABEL-BETH-MAACAH", "Abel-Beth-Maacah"),
            ("AARON'S ROD", "Aaron's Rod"),
            ("A.D.", "A.D."),
            ("ΛΌΓΟΣ", "Λόγος"),
            ("ÉDEN (JARDIN)", "Éden (Jardin)"),
            ("03588", "03588"),
            ("H0430", "H0430"),
            ("11.10", "11.10"),
            ("Aaron the PRIEST", "Aaron the PRIEST"),
            ("אָב", "אָב"),
            ("愛", "愛"),
            ("", ""),
        ] {
            assert_eq!(shown_keys(&words, vec![key.into()]), [shown]);
        }
        let codes = module(&[("ModDrv", "zLD"), ("Feature", "GreekParse")]);
        assert_eq!(shown_keys(&codes, vec!["N-NSF".into()]), ["N-NSF"]);
        let kept = module(&[("ModDrv", "zLD"), ("CaseSensitiveKeys", "true")]);
        assert_eq!(shown_keys(&kept, vec!["AARON".into()]), ["AARON"]);
    }

    #[test]
    fn what_a_link_names() {
        for (target, reference) in [
            ("passage:Genesis 4-7", Some("Genesis 4-7")),
            ("osis:Gen.4-Gen.7", Some("Gen.4-Gen.7")),
            ("osis:Bible:Gen.4", Some("Gen.4")),
            ("osis:Gen.4.1:Gen.4.3", Some("Gen.4.1:Gen.4.3")),
            ("https://example.org", None),
            ("osis:", None),
            ("passage:", None),
        ] {
            assert_eq!(linked_reference(target), reference, "{target}");
        }
    }
}
