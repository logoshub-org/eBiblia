// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The same timings as `bench`, through SWORD, reading a chapter the way SwordKit's swx_read_chapter does (raw entries,
// introductions on, the key stepped verse by verse). For comparison only.
//
// build: clang++ -O2 -std=c++17 -I ~/source/sword-git/include -I ~/swordbuild/include tools/sword_probe.cpp \
//          -L ~/swordbuild -lsword -Wl,-rpath,$HOME/swordbuild -o target/sword_probe
// usage: target/sword_probe <module root> <Module>

#include <swmgr.h>
#include <swmodule.h>
#include <versekey.h>
#include <chrono>
#include <cstdio>
#include <string>
#include <vector>

using namespace sword;
using Clock = std::chrono::steady_clock;

static double ms(Clock::time_point since) {
	return std::chrono::duration<double, std::milli>(Clock::now() - since).count();
}

static std::string chapterOf(const char *keyText) {
	std::string s(keyText);
	size_t colon = s.rfind(':');
	return colon == std::string::npos ? s : s.substr(0, colon);
}

// SwordKit's loop, raw path
static size_t readChapter(SWModule *module, const char *reference, std::vector<std::string> &texts) {
	texts.clear();
	VerseKey *key = SWDYNAMIC_CAST(VerseKey, module->getKey());
	key->setIntros(true);
	key->setText(reference);
	key->setVerse(0);
	module->stripText();
	const std::string chapterName = chapterOf(module->getKeyText());
	std::string current;
	size_t bytes = 0;
	do {
		const char *raw = module->getRawEntry();
		texts.push_back(raw);
		bytes += texts.back().size();
		(*module->getKey())++;
		module->stripText();
		current = chapterOf(module->getKeyText());
	} while (current == chapterName && module->getKey()->popError() != KEYERR_OUTOFBOUNDS);
	return bytes;
}


// SwordKit's decoding and key normalising (sword_flat_ext.cpp), copied, so the output is what the app gets.
static bool isValidUTF8(const unsigned char *s) {
	while (*s) {
		int extra = 0;
		if (*s < 0x80) extra = 0;
		else if ((*s & 0xE0) == 0xC0 && *s >= 0xC2) extra = 1;
		else if ((*s & 0xF0) == 0xE0) extra = 2;
		else if ((*s & 0xF8) == 0xF0 && *s <= 0xF4) extra = 3;
		else return false;
		++s;
		for (int i = 0; i < extra; ++i, ++s) if ((*s & 0xC0) != 0x80) return false;
	}
	return true;
}
static void appendCodePoint(std::string &out, unsigned int c) {
	if (c < 0x80) out += (char)c;
	else if (c < 0x800) { out += (char)(0xC0 | (c >> 6)); out += (char)(0x80 | (c & 0x3F)); }
	else { out += (char)(0xE0 | (c >> 12)); out += (char)(0x80 | ((c >> 6) & 0x3F)); out += (char)(0x80 | (c & 0x3F)); }
}
static std::string windows1252ToUTF8(const char *bytes) {
	static const unsigned int high[32] = {
		0x20AC, 0x0081, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x008D, 0x017D, 0x008F,
		0x0090, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x009D, 0x017E, 0x0178 };
	std::string out;
	for (const unsigned char *p = (const unsigned char *)bytes; *p; ++p) appendCodePoint(out, (*p >= 0x80 && *p < 0xA0) ? high[*p - 0x80] : *p);
	return out;
}
static std::string decode(const char *raw, bool unicode) {
	if (!raw) return "";
	if (unicode && isValidUTF8((const unsigned char *)raw)) return raw;
	return windows1252ToUTF8(raw);
}
static std::string normalisedKey(const std::string &key) {
	size_t begin = key.find_first_not_of(" \t\r\n");
	if (begin == std::string::npos) return "";
	size_t end = key.find_last_not_of(" \t\r\n");
	std::string k = key.substr(begin, end - begin + 1);
	for (size_t i = 0; i < k.size(); ++i) k[i] = (char)tolower((unsigned char)k[i]);
	bool allDigits = !k.empty();
	for (size_t i = 0; i < k.size(); ++i) if (!isdigit((unsigned char)k[i])) allDigits = false;
	if (allDigits) { size_t nz = k.find_first_not_of('0'); return nz == std::string::npos ? "0" : k.substr(nz); }
	return k;
}
static std::string escaped(const std::string &s) {
	std::string t;
	for (char c : s) { if (c == '\n') t += "\\n"; else if (c == '\t') t += "\\t"; else t += c; }
	return t;
}
// swx_read_entry, copied: false when not found
static bool readEntry(SWModule *module, const char *key, std::string &foundKey, std::string &text) {
	const std::string wanted = normalisedKey(key);
	std::vector<std::string> candidates;
	candidates.push_back(key);
	bool numeric = !wanted.empty();
	for (size_t i = 0; i < wanted.size(); ++i) if (!isdigit((unsigned char)wanted[i])) numeric = false;
	if (numeric) {
		candidates.push_back(wanted);
		for (size_t width = 4; width <= 5; ++width) if (wanted.size() < width) candidates.push_back(std::string(width - wanted.size(), '0') + wanted);
	}
	const bool unicode = module->isUnicode();
	for (size_t i = 0; i < candidates.size(); ++i) {
		module->setKey(candidates[i].c_str());
		const char *bytes = module->getRawEntry();
		if (module->popError()) continue;
		const std::string actual = decode(module->getKeyText(), true);
		if (normalisedKey(actual) != wanted) continue;
		foundKey = actual;
		text = decode(bytes, unicode);
		return true;
	}
	return false;
}

int main(int argc, char **argv) {
	if (argc == 4 && (std::string(argv[3]) == "--walk" || std::string(argv[3]) == "--keys" || std::string(argv[3]) == "--entries")) {
		// a dictionary: --walk every entry as mod2imp steps through them (key, a tab, text); --keys as SwordKit's
		// swx_dictionary_keys lists them; --entries each key read from stdin as swx_read_entry finds it (asked, a tab,
		// found key or "-", a tab, text); all decoded as SwordKit decodes
		SWMgr mgr(argv[1]);
		SWModule *module = mgr.getModule(argv[2]);
		if (!module) return 1;
		std::string mode = argv[3];
		const bool unicode = module->isUnicode();
		if (mode == "--walk") {
			for ((*module) = TOP; !module->popError(); (*module)++) {
				std::string key = decode(module->getKeyText(), true);
				std::string text = decode(module->getRawEntry(), unicode);
				printf("%s\t%s\n", escaped(key).c_str(), escaped(text).c_str());
			}
		} else if (mode == "--keys") {
			module->setSkipConsecutiveLinks(true);
			*module = TOP;
			module->getRawEntry();
			while (!module->popError()) {
				const char *text = module->getKeyText();
				if (text) printf("%s\n", escaped(text).c_str());
				(*module)++;
			}
		} else {
			char line[4096];
			while (fgets(line, sizeof line, stdin)) {
				std::string key = line;
				while (!key.empty() && (key.back() == '\n' || key.back() == '\r')) key.pop_back();
				std::string found, text;
				if (!key.empty() && readEntry(module, key.c_str(), found, text))
					printf("%s\t%s\t%s\n", escaped(key).c_str(), escaped(found).c_str(), escaped(text).c_str());
				else
					printf("%s\t-\t\n", escaped(key).c_str());
			}
		}
		return 0;
	}
	if (argc == 5 && std::string(argv[3]) == "--chapter") {
		// one chapter as SwordKit reads it, an entry a line: verse, a tab, the text (newlines as \n)
		SWMgr mgr(argv[1]);
		SWModule *module = mgr.getModule(argv[2]);
		if (!module) return 1;
		std::vector<std::string> texts;
		readChapter(module, argv[4], texts);
		for (size_t v = 0; v < texts.size(); v++) {
			std::string t;
			for (char c : texts[v]) { if (c == '\n') t += "\\n"; else t += c; }
			printf("%zu\t%s\n", v, t.c_str());
		}
		return 0;
	}
	if (argc != 3) {
		fprintf(stderr, "usage: sword_probe <module root> <Module> [--chapter <reference> | --walk | --keys | --entries]\n");
		return 2;
	}
	setvbuf(stdout, NULL, _IONBF, 0);
	std::vector<std::string> texts;
	auto t = Clock::now();
	SWMgr *mgr = new SWMgr(argv[1]);
	SWModule *module = mgr->getModule(argv[2]);
	if (!module) {
		fprintf(stderr, "no module %s\n", argv[2]);
		return 1;
	}
	double opened = ms(t);
	t = Clock::now();
	size_t bytes = readChapter(module, "Ps 119", texts);
	printf("%s (SWORD): opened in %.3f ms\n", argv[2], opened);
	printf("Psalm 119 cold: %.3f ms (%zu entries, %zu bytes)\n", ms(t), texts.size(), bytes);

	const int runs = 100;
	t = Clock::now();
	for (int i = 0; i < runs; i++) readChapter(module, "Ps 119", texts);
	printf("Psalm 119 warm: %.4f ms (mean of %d)\n", ms(t) / runs, runs);

	t = Clock::now();
	for (int c = 1; c <= 150; c++) readChapter(module, ("Ps " + std::to_string(c)).c_str(), texts);
	printf("Psalms 1-150 in order: %.3f ms\n", ms(t));

	delete mgr;
	mgr = new SWMgr(argv[1]);
	module = mgr->getModule(argv[2]);
	VerseKey *vk = SWDYNAMIC_CAST(VerseKey, module->getKey());
	const VersificationMgr::System *v11n = VersificationMgr::getSystemVersificationMgr()->getVersificationSystem(vk->getVersificationSystem());
	size_t chapters = 0, total = 0;
	t = Clock::now();
	for (int b = 0; b < v11n->getBookCount(); b++) {
		const VersificationMgr::Book *book = v11n->getBook(b);
		for (int c = 1; c <= book->getChapterMax(); c++) {
			total += readChapter(module, (std::string(book->getOSISName()) + " " + std::to_string(c)).c_str(), texts);
			chapters++;
		}
	}
	printf("Whole Bible, opened fresh: %zu chapters, %.1f MB of text in %.1f ms\n", chapters, total / 1e6, ms(t));
	delete mgr;
	return 0;
}
