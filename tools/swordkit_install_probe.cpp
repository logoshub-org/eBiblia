// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// What SwordKit 0.2.0's install manager does (its C layer, Core/sword_flat_ext.cpp at cfc0f32, linked unchanged, over a Mac
// build of SWORD), observed from outside for writing ebfetch and comparing with it. The host's HTTP
// is curl here (as SwordKit's is URLSession or Android's client): every request SWORD makes is printed, so what is asked
// for, in what order, and what is left on disk can be seen. Black box: this calls SwordKit's functions as the apps did; it
// is not derived from SWORD's code. It links SwordKit and SWORD only to run here as a test tool, never shipped.
//
// Built by tools/parity_fetch.sh. Usage (each opens the install manager on <base>, as SwordInstallManager did):
//   swordkit_install_probe sources <base> [--reset]           the sources (swx_install_sources)
//   swordkit_install_probe sync <base>                        syncConfig (the master repository list), then the sources
//   swordkit_install_probe refresh <base> <caption>           refreshRemoteSource
//   swordkit_install_probe list <base> <caption> <library>    getRemoteModInfoList against the library
//   swordkit_install_probe install <base> <caption> <library> <Module>   remoteInstallModule into the library
//   swordkit_install_probe uninstall <base> <library> <Module>
// With FETCH_ROOT set, a URL is served from that folder (FETCH_ROOT/<host>/<path>) instead of the network, so a run can be
// repeated offline; a folder is served from its index.html; a missing file is an HTTP error (-5).
// Prints "fetch <url> <code> <bytes>" for each request, "status <message> <total> <completed>" for SWORD's reports,
// "result <code>" for the call, then what the call gives.

#include "sword_flat_ext.h"
#include <flatapi.h>

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <iostream>
#include <string>
#include <sys/stat.h>

namespace {

int fetch(void *, const struct swx_http_request *request, const struct swx_http_hooks *hooks, unsigned char **body,
          unsigned long *length) {
	std::string url = request->url;
	std::string data;
	int code = 0;
	const char *root = getenv("FETCH_ROOT");
	if(root && *root) {
		std::string path = std::string(root) + "/" + url.substr(url.find("://") + 3);
		struct stat st;
		// a folder is served from its index.html (a listing saved from the server)
		if(stat(path.c_str(), &st) == 0 && S_ISDIR(st.st_mode)) path += "/index.html";
		FILE *f = fopen(path.c_str(), "rb");
		if(!f || (stat(path.c_str(), &st) == 0 && S_ISDIR(st.st_mode))) {
			if(f) fclose(f);
			code = -5;
		} else {
			char buf[65536];
			for(size_t n; (n = fread(buf, 1, sizeof buf, f)) > 0;) data.append(buf, n);
			fclose(f);
		}
	} else {
		std::string command = "curl -sS -f -L --max-time 120 '";
		for(char c : url) {
			if(c == '\'') command += "'\\''"; else command += c;
		}
		command += "'";
		FILE *p = popen(command.c_str(), "r");
		if(!p) {
			code = -10;
		} else {
			char buf[65536];
			for(size_t n; (n = fread(buf, 1, sizeof buf, p)) > 0;) data.append(buf, n);
			int status = pclose(p);
			if(status != 0) code = -5;
		}
	}
	std::cout << "fetch " << url << " " << code << " " << data.size() << "\n";
	if(code != 0) return code;
	if(hooks && hooks->progress) hooks->progress(hooks->transport, data.size(), data.size());
	*body = (unsigned char *)malloc(data.size() + 1);
	memcpy(*body, data.data(), data.size());
	*length = data.size();
	return 0;
}

void status(const char *message, unsigned long total, unsigned long completed, void *) {
	std::cout << "status " << (message ? message : "") << " " << total << " " << completed << "\n";
}

void printSources(SWXHANDLE install) {
	int count = 0;
	struct swx_source *sources = swx_install_sources(install, &count);
	for(int i = 0; i < count; ++i)
		std::cout << "source " << sources[i].type << "|" << sources[i].caption << "|" << sources[i].source << "|"
		          << sources[i].directory << "|" << sources[i].uid << "|" << sources[i].package_preference << "\n";
	swx_free_sources(sources, count);
}

const char *text(const char *s) { return s ? s : ""; }

} // namespace

int main(int argc, char **argv) {
	std::string mode = argc > 2 ? argv[1] : "";
	if(mode.empty()) { std::cerr << "usage: swordkit_install_probe sources|sync|refresh|list|install|uninstall <base> ...\n"; return 2; }
	swx_set_http_fetch(&fetch, 0);
	bool reset = argc > 3 && std::string(argv[3]) == "--reset";
	SWXHANDLE install = swx_install_new(argv[2], reset ? 1 : 0, &status, 0);
	if(!install) { std::cerr << "no install manager\n"; return 1; }
	org_crosswire_sword_InstallMgr_setUserDisclaimerConfirmed((SWHANDLE)install);
	if(mode == "sources") {
		printSources(install);
	} else if(mode == "sync") {
		int result = org_crosswire_sword_InstallMgr_syncConfig((SWHANDLE)install);
		std::cout << "result " << result << "\n";
		swx_install_delete(install);
		install = swx_install_new(argv[2], 0, &status, 0);
		printSources(install);
	} else if(mode == "refresh" && argc == 4) {
		int result = org_crosswire_sword_InstallMgr_refreshRemoteSource((SWHANDLE)install, argv[3]);
		std::cout << "result " << result << "\n";
	} else if(mode == "list" && argc == 5) {
		SWHANDLE mgr = org_crosswire_sword_SWMgr_newWithPath(argv[4]);
		const struct org_crosswire_sword_ModInfo *info =
			org_crosswire_sword_InstallMgr_getRemoteModInfoList((SWHANDLE)install, mgr, argv[3]);
		for(; info && info->name; ++info)
			std::cout << "module " << info->name << "|" << text(info->delta) << "|" << text(info->version) << "|"
			          << text(info->category) << "|" << text(info->language) << "|" << text(info->description) << "\n";
		org_crosswire_sword_SWMgr_delete(mgr);
	} else if(mode == "install" && argc == 6) {
		SWHANDLE mgr = org_crosswire_sword_SWMgr_newWithPath(argv[4]);
		int result = org_crosswire_sword_InstallMgr_remoteInstallModule((SWHANDLE)install, mgr, argv[3], argv[5]);
		std::cout << "result " << result << "\n";
		org_crosswire_sword_SWMgr_delete(mgr);
	} else if(mode == "uninstall" && argc == 5) {
		SWHANDLE mgr = org_crosswire_sword_SWMgr_newWithPath(argv[3]);
		int result = org_crosswire_sword_InstallMgr_uninstallModule((SWHANDLE)install, mgr, argv[4]);
		std::cout << "result " << result << "\n";
		org_crosswire_sword_SWMgr_delete(mgr);
	} else {
		std::cerr << "bad arguments\n";
		return 2;
	}
	swx_install_delete(install);
	return 0;
}
