// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// What SWORD makes of references typed by a reader, observed through its API as SwordKit 0.2.0's C layer called it
// (swx_parse_passage: VerseKey::parseVerseList with expandRange, default "Gen 1:1"), for comparing with
// ebversification. Black box: this calls SWORD; it is not derived from SWORD's code. It links SWORD only to run here as a test tool, never shipped.
//
// build: clang++ -O2 -std=c++17 -w -I ~/source/sword-git/include -I ~/swordbuild/include tools/ref_probe.cpp \
//          -L ~/swordbuild -lsword -Wl,-rpath,$HOME/swordbuild -o target/ref_probe
// usage: target/ref_probe <locales.d folder> <locale> <versification> < references
//        target/ref_probe <locales.d folder> <locale> <versification> --books
//        target/ref_probe <locales.d folder> <locale> <versification> --osis < references
//
// For each line of input: "ref <the line>", then "verse <key text>" for each verse it expands to, then "osis <OSIS
// reference of each element, unexpanded>"; with --osis, "verse <OSIS id>" and no osis line. With --books: "book <OSIS id> <name in the locale>\t<preferred abbreviation>".

#include <localemgr.h>
#include <listkey.h>
#include <versekey.h>
#include <iostream>
#include <string>

using namespace sword;

int main(int argc, char **argv) {
	if (argc < 4) { std::cerr << "usage: ref_probe <locales.d> <locale> <versification> [--books]\n"; return 2; }
	LocaleMgr::setSystemLocaleMgr(new LocaleMgr(argv[1]));
	LocaleMgr::getSystemLocaleMgr()->setDefaultLocaleName(argv[2]);
	VerseKey parser;
	parser.setVersificationSystem(argv[3]);
	if (argc > 4 && std::string(argv[4]) == "--books") {
		parser.setPosition(TOP);
		int last = -1;
		for (; !parser.popError(); parser.increment()) {
			if (parser.getBook() != last || parser.getTestament() * 1000 + parser.getBook() != last) {
				int id = parser.getTestament() * 1000 + parser.getBook();
				if (id != last) {
					std::cout << "book " << parser.getOSISBookName() << " " << parser.getBookName() << "\t"
					          << parser.getBookAbbrev() << "\n";
					last = id;
				}
			}
			parser.setChapter(parser.getChapterMax());
			parser.setVerse(parser.getVerseMax());
		}
		return 0;
	}
	const bool osis = argc > 4 && std::string(argv[4]) == "--osis";
	std::string line;
	while (std::getline(std::cin, line)) {
		std::cout << "ref " << line << "\n";
		ListKey list = parser.parseVerseList(line.c_str(), "Gen 1:1", true);
		for (list.setPosition(TOP); !list.popError(); list.increment()) {
			SWKey *element = list.getElement();
			VerseKey *vk = SWDYNAMIC_CAST(VerseKey, element);
			const char *text = osis && vk ? vk->getOSISRef() : (element ? element->getText() : list.getText());
			if (text && *text) std::cout << "verse " << text << "\n";
		}
		if (osis) continue;
		ListKey ranges = parser.parseVerseList(line.c_str(), "Gen 1:1", false);
		std::cout << "osis";
		for (int i = 0; i < ranges.getCount(); ++i) {
			SWKey *element = ranges.getElement(i);
			VerseKey *vk = SWDYNAMIC_CAST(VerseKey, element);
			std::cout << " " << (vk ? (vk->isBoundSet() ? vk->getOSISRefRangeText() : vk->getOSISRef()) : element->getText());
		}
		std::cout << "\n";
	}
	return 0;
}
