// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// What SwordKit 0.2.0 itself gives the apps, through its own C layer (SwordKit's Core/sword_flat_ext.cpp at cfc0f32, linked
// unchanged, over a Mac build of SWORD), for comparing with ebmodules and ebversification. Black box: this calls SwordKit's functions as the apps did; it is not derived from SWORD's code.
// It links SwordKit and SWORD only to run here as a test tool, never shipped.
//
// Built by tools/parity_swordkit.sh. Usage:
//   swordkit_probe library [--no-list] <library folder> <features file> < queries
//       Queries, one per line: "module <name>" opens a module (org_crosswire_sword_SWMgr_getModuleByName, as SwordLibrary
//       did), "key <key>" asks for one of its conf entries. Prints "list <name>" for each module of the flat API's list
//       (org_crosswire_sword_SWMgr_getModInfoList: SwordLibrary.moduleNames; left out with --no-list, for a library with a
//       locked module, where SWORD's list runs past its end), then for each module:
//         module <name>                   ("missing" on the next line when SWORD has no such module)
//         <field> <value>                 each field of swx_module_info, "-" for null
//         feature <name> <0|1>            swx_module_has_feature for each line of the features file
//         entry <key> <value>             swx_module_config_entry for each key asked, "-" when there is none
//   swordkit_probe books <locales.d> <locale> <system> ...
//       swx_init_locale(locales.d, [locale]), then "locale <the locale SWORD chose>", "systems <swx_versification_systems>",
//       and for each system named: "system <name>", then for each book of swx_versification_books
//       "book <OSIS id> <0|1 new testament> <name>", "verses <OSIS id> <each chapter's verse count>" and
//       "english <OSIS id> <swx_english_book_name(name)>".
//   swordkit_probe refs <locales.d> <locale> <system> < references
//       swx_init_locale as above, then for each line: "ref <line>", and "verse <text>" for each string of
//       swx_parse_passage(line, system) (SWORD's text, before SwordLibrary.referenceString's Roman numerals).
//   swordkit_probe stripped <library folder> <module> < keys
//       For each key: "<key> TAB <status> TAB <text>", the text swx_read_stripped gives (what the apps' search showed in
//       a result row), with the manager's options as org_crosswire_sword_SWMgr_newWithPath leaves them
//       (crates/ebtext/tools/parity_stripped.sh).
//   swordkit_probe search <library folder> <module> < searches
//       SWORD's own search without an index, through the flat API as the apps' tests call it
//       (org_crosswire_sword_SWModule_search, case-insensitive; an entry attribute matched whole; all words within
//       one verse, not SWORD's default window across verses): each line "<type> TAB <scope> TAB <term>", the type
//       SWORD's (0 a regular expression, -1 a phrase, -2 all words, -3 an entry attribute such as Word//Lemma./G25/), the
//       scope a SWORD range ("Gen-Mal") or empty for all. Prints "search TAB <the line>", then "hit TAB <OSIS ref>" for
//       each hit, in SWORD's order (crates/ebsearch/tools/parity_search.sh).
// Values are bytes, with \\, \n, \r, \t, and bytes below 0x20 or from 0x7f escaped (\xNN); a value "-" is written \x2d.

#include "sword_flat_ext.h"
#include <flatapi.h>
#include <localemgr.h>
#include <versekey.h>
#include <swmodule.h>

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <iostream>
#include <string>
#include <vector>

namespace {

std::string esc(const char *value) {
	if(!value) return "-";
	std::string out;
	for(const unsigned char *p = (const unsigned char *)value; *p; ++p) {
		unsigned char c = *p;
		if(c == '\\') out += "\\\\";
		else if(c == '\n') out += "\\n";
		else if(c == '\r') out += "\\r";
		else if(c == '\t') out += "\\t";
		else if(c < 0x20 || c >= 0x7f) {
			char buf[8];
			snprintf(buf, sizeof buf, "\\x%02x", c);
			out += buf;
		} else out += (char)c;
	}
	return out == "-" ? "\\x2d" : out;
}

void initLocale(const char *folder, const char *locale) {
	const char *preferred[1] = { locale };
	swx_init_locale(folder, preferred, 1);
	std::cout << "locale " << sword::LocaleMgr::getSystemLocaleMgr()->getDefaultLocaleName() << "\n";
}

int library(int argc, char **argv) {
	int at = 2;
	bool list = true;
	if(at < argc && std::string(argv[at]) == "--no-list") { list = false; ++at; }
	if(argc - at != 2) { std::cerr << "usage: swordkit_probe library [--no-list] <folder> <features file> < queries\n"; return 2; }
	std::vector<std::string> features;
	std::ifstream ff(argv[at + 1]);
	for(std::string line; std::getline(ff, line);) if(!line.empty()) features.push_back(line);

	SWHANDLE mgr = org_crosswire_sword_SWMgr_newWithPath(argv[at]);
	if(list) {
		const struct org_crosswire_sword_ModInfo *info = org_crosswire_sword_SWMgr_getModInfoList(mgr);
		for(; info && info->name; ++info) std::cout << "list " << esc(info->name) << "\n";
	}
	SWXHANDLE module = 0;
	for(std::string line; std::getline(std::cin, line);) {
		if(line.compare(0, 7, "module ") == 0) {
			std::string name = line.substr(7);
			std::cout << "module " << esc(name.c_str()) << "\n";
			module = (SWXHANDLE)org_crosswire_sword_SWMgr_getModuleByName(mgr, name.c_str());
			if(!module) { std::cout << "missing\n"; continue; }
			struct swx_module_info m;
			if(swx_module_info(module, &m) != 0) { std::cout << "noinfo\n"; continue; }
			std::cout << "source_type " << esc(m.source_type) << "\n"
			          << "versification " << esc(m.versification) << "\n"
			          << "right_to_left " << m.right_to_left << "\n"
			          << "unicode " << m.unicode << "\n"
			          << "osis_q_to_tick " << m.osis_q_to_tick << "\n"
			          << "verse_keyed " << m.verse_keyed << "\n"
			          << "greek_accents " << m.declares_greek_accents << "\n"
			          << "hebrew_points " << m.declares_hebrew_points << "\n"
			          << "cantillation " << m.declares_cantillation << "\n"
			          << "type " << esc(m.type) << "\n"
			          << "category " << esc(m.category) << "\n"
			          << "description " << esc(m.description) << "\n"
			          << "language " << esc(m.language) << "\n"
			          << "version " << esc(m.version) << "\n"
			          << "cipher_key " << esc(m.cipher_key) << "\n";
			swx_free_module_info(&m);
			for(size_t i = 0; i < features.size(); ++i)
				std::cout << "feature " << features[i] << " " << swx_module_has_feature(module, features[i].c_str()) << "\n";
		} else if(line.compare(0, 4, "key ") == 0 && module) {
			std::string key = line.substr(4);
			char *value = 0;
			int status = swx_module_config_entry(module, key.c_str(), &value);
			std::cout << "entry " << esc(key.c_str()) << " " << (status == 0 ? esc(value) : std::string("-")) << "\n";
			free(value);
		}
	}
	org_crosswire_sword_SWMgr_delete(mgr);
	return 0;
}

int books(int argc, char **argv) {
	if(argc < 4) { std::cerr << "usage: swordkit_probe books <locales.d> <locale> <system> ...\n"; return 2; }
	initLocale(argv[2], argv[3]);
	int count = 0;
	char **systems = swx_versification_systems(&count);
	std::cout << "systems";
	for(int i = 0; i < count; ++i) std::cout << " " << systems[i];
	std::cout << "\n";
	swx_free_strings(systems, count);
	for(int s = 4; s < argc; ++s) {
		std::cout << "system " << argv[s] << "\n";
		struct swx_versification v;
		if(swx_versification_books(argv[s], &v) != 0) { std::cout << "none\n"; continue; }
		for(int b = 0; b < v.count; ++b) {
			const struct swx_book &book = v.books[b];
			std::cout << "book " << book.osis_name << " " << book.new_testament << " " << esc(book.name) << "\n";
			std::cout << "verses " << book.osis_name;
			for(int c = 0; c < book.chapters; ++c) std::cout << " " << book.verses_per_chapter[c];
			std::cout << "\n";
			char *english = swx_english_book_name(book.name);
			std::cout << "english " << book.osis_name << " " << esc(english) << "\n";
			free(english);
		}
		swx_free_versification(&v);
	}
	return 0;
}

int refs(int argc, char **argv) {
	if(argc != 5) { std::cerr << "usage: swordkit_probe refs <locales.d> <locale> <system> < references\n"; return 2; }
	initLocale(argv[2], argv[3]);
	for(std::string line; std::getline(std::cin, line);) {
		std::cout << "ref " << line << "\n";
		int count = 0;
		char **verses = swx_parse_passage(line.c_str(), argv[4], &count);
		for(int i = 0; i < count; ++i) std::cout << "verse " << verses[i] << "\n";
		swx_free_strings(verses, count);
	}
	return 0;
}

int stripped(int argc, char **argv) {
	if(argc != 4) { std::cerr << "usage: swordkit_probe stripped <library folder> <module> < keys\n"; return 2; }
	SWHANDLE mgr = org_crosswire_sword_SWMgr_newWithPath(argv[2]);
	SWXHANDLE module = (SWXHANDLE)org_crosswire_sword_SWMgr_getModuleByName(mgr, argv[3]);
	if(!module) { std::cout << "missing\n"; return 1; }
	for(std::string line; std::getline(std::cin, line);) {
		char *text = 0;
		int status = swx_read_stripped(module, line.c_str(), &text);
		std::cout << line << "\t" << status << "\t" << esc(text) << "\n";
		free(text);
	}
	org_crosswire_sword_SWMgr_delete(mgr);
	return 0;
}

int searches(int argc, char **argv) {
	if(argc != 4) { std::cerr << "usage: swordkit_probe search <library folder> <module> < searches\n"; return 2; }
	SWHANDLE mgr = org_crosswire_sword_SWMgr_newWithPath(argv[2]);
	SWHANDLE module = org_crosswire_sword_SWMgr_getModuleByName(mgr, argv[3]);
	if(!module) { std::cout << "missing\n"; return 1; }
	struct swx_module_info info;
	std::string system = "KJV";
	if(swx_module_info((SWXHANDLE)module, &info) == 0) {
		if(info.versification && *info.versification) system = info.versification;
		swx_free_module_info(&info);
	}
	for(std::string line; std::getline(std::cin, line);) {
		size_t tab = line.find('\t');
		size_t tab2 = tab == std::string::npos ? tab : line.find('\t', tab + 1);
		if(tab2 == std::string::npos) continue;
		int type = atoi(line.substr(0, tab).c_str());
		std::string scope = line.substr(tab + 1, tab2 - tab - 1);
		std::string term = line.substr(tab2 + 1);
		std::cout << "search\t" << line << "\n";
		const struct org_crosswire_sword_SearchHit *hit =
			org_crosswire_sword_SWModule_search(module, term.c_str(), type,
			                                     2 /* REG_ICASE */ | (type == -3 ? sword::SWModule::SEARCHFLAG_MATCHWHOLEENTRY : 0)
			                                         | (type == -2 ? sword::SWModule::SEARCHFLAG_STRICTBOUNDARIES : 0),
			                                     scope.empty() ? 0 : scope.c_str(), 0);
		for(; hit && hit->key; ++hit) {
			sword::VerseKey key;
			key.setVersificationSystem(system.c_str());
			key.setText(hit->key);
			std::cout << "hit\t" << key.getOSISRef() << "\n";
		}
	}
	org_crosswire_sword_SWMgr_delete(mgr);
	return 0;
}

} // namespace

int main(int argc, char **argv) {
	std::string mode = argc > 1 ? argv[1] : "";
	if(mode == "library") return library(argc, argv);
	if(mode == "books") return books(argc, argv);
	if(mode == "refs") return refs(argc, argv);
	if(mode == "stripped") return stripped(argc, argv);
	if(mode == "search") return searches(argc, argv);
	std::cerr << "usage: swordkit_probe library|books|refs|stripped|search ...\n";
	return 2;
}
