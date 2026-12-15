// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// What SWORD makes of a library folder, observed through its public API as SwordKit 0.2.0's C layer calls it, for
// comparing with ebmodules (`src/bin/librarydump.rs`, `tools/parity_library.sh`). Black box: this calls SWORD, it is not
// derived from SWORD's code. It links SWORD only to run here as a test tool, never shipped.
//
// build: clang++ -O2 -std=c++17 -w -I ~/source/sword-git/include -I ~/swordbuild/include tools/library_probe.cpp \
//          -L ~/swordbuild -lsword -Wl,-rpath,$HOME/swordbuild -o target/library_probe
// usage: target/library_probe <library folder>
//        target/library_probe install <library folder> <source folder>   as SwordKit's swx_install_from_folder
//        target/library_probe remove <library folder> <Module>            as SwordKit's uninstall (InstallMgr::removeModule)
//
// Prints, for each module of SWORD's manager, by name (the listed ones, then the utility ones):
//   module <name>
//   utility                    a utility module (Category=Utility), which SWORD does not list
//   flatmissing                listed by the manager, but missing from the flat API's getModInfoList (SwordKit's
//                              `moduleNames`): one module goes missing there for each module with an empty CipherKey,
//                              so the flat list is not asked for when the library has one
//   type <value>               SWModule::getType
//   description <value>        SWModule::getDescription
//   unicode <0|1>              SWModule::isUnicode
//   versekeyed <0|1>           the module's key is a VerseKey
//   entry <key> <value>        each entry of the module's config, in SWORD's order
//   get <key> <value>          getConfigEntry(key) for each key, and for some keys in other cases; "-" for none
// Values are bytes with (in names and keys, spaces too) \\, \n, \r, \t, and bytes below 0x20 or 0x7f and above escaped (\xNN).

#include <flatapi.h>
#include <installmgr.h>
#include <swmgr.h>
#include <swmodule.h>
#include <versekey.h>
#include <cstdio>
#include <set>
#include <string>
#include <vector>

using namespace sword;

static std::string esc(const char *s, bool key = false) {
	if (!s) return "-";
	std::string out;
	for (const unsigned char *p = (const unsigned char *)s; *p; ++p) {
		unsigned char c = *p;
		if (c == '\\') out += "\\\\";
		else if (c == '\n') out += "\\n";
		else if (c == '\r') out += "\\r";
		else if (c == '\t') out += "\\t";
		else if (c < 0x20 || c >= 0x7f || (key && c == ' ')) { char b[5]; snprintf(b, sizeof b, "\\x%02x", c); out += b; }
		else out += (char)c;
	}
	if (out == "-") return "\\x2d";   // "-" means none
	return out;
}

int main(int argc, char **argv) {
	if (argc == 4 && std::string(argv[1]) == "install") {
		SWMgr dest(argv[2]);
		SWMgr source(argv[3]);
		InstallMgr installer;
		for (ModMap::iterator it = source.getModules().begin(); it != source.getModules().end(); ++it) {
			printf("install %s %d\n", it->first.c_str(), installer.installModule(&dest, argv[3], it->first.c_str()));
		}
		return 0;
	}
	if (argc == 4 && std::string(argv[1]) == "remove") {
		SWMgr mgr(argv[2]);
		InstallMgr installer;
		printf("remove %s %d\n", argv[3], installer.removeModule(&mgr, argv[3]));
		return 0;
	}
	if (argc != 2) { fprintf(stderr, "usage: library_probe <library folder>\n"); return 2; }
	const char *path = argv[1];

	SWMgr mgr(path);

	// the list as SwordKit gets it, unless a module is locked with no key: then SWORD 1.9's getModInfoList leaves out
	// another module for each such one, and with no other module reads past its list's end and crashes
	bool lockedEmpty = false;
	for (ModMap::iterator it = mgr.getModules().begin(); it != mgr.getModules().end(); ++it) {
		const char *key = it->second->getConfigEntry("CipherKey");
		if (key && !*key) lockedEmpty = true;
	}
	SWHANDLE flat = lockedEmpty ? 0 : org_crosswire_sword_SWMgr_newWithPath(path);
	std::set<std::string> listed;
	for (const org_crosswire_sword_ModInfo *info = flat ? org_crosswire_sword_SWMgr_getModInfoList(flat) : 0; info && info->name; ++info) {
		listed.insert(info->name);
	}

	// every module, through the manager: the listed ones, then the utility ones (std::map: in name order)
	for (int util = 0; util < 2; ++util) {
		ModMap &modules = util ? mgr.getUtilModules() : mgr.getModules();
		for (ModMap::iterator it = modules.begin(); it != modules.end(); ++it) {
			SWModule *module = it->second;
			printf("module %s\n", esc(it->first.c_str(), true).c_str());
			if (util) printf("utility\n");
			else if (flat && !listed.count(it->first.c_str())) printf("flatmissing\n");
			printf("type %s\n", esc(module->getType()).c_str());
			printf("description %s\n", esc(module->getDescription()).c_str());
			printf("unicode %d\n", module->isUnicode() ? 1 : 0);
			printf("versekeyed %d\n", SWDYNAMIC_CAST(VerseKey, module->getKey()) ? 1 : 0);
			std::vector<std::string> keys;
			const ConfigEntMap &config = module->getConfig();
			for (ConfigEntMap::const_iterator e = config.begin(); e != config.end(); ++e) {
				printf("entry %s %s\n", esc(e->first.c_str(), true).c_str(), esc(e->second.c_str()).c_str());
				if (keys.empty() || keys.back() != e->first.c_str()) keys.push_back(e->first.c_str());
			}
			// is a key found in another case?
			for (const char *k : { "about", "ABOUT", "description", "Missing" }) keys.push_back(k);
			for (const std::string &k : keys) printf("get %s %s\n", esc(k.c_str(), true).c_str(), esc(module->getConfigEntry(k.c_str())).c_str());
		}
	}
	if (flat) org_crosswire_sword_SWMgr_delete(flat);
	return 0;
}
