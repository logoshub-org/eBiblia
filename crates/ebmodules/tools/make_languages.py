#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""Remakes ebmodules' table of languages, scripts and regions (src/languages.tsv) from IANA's language subtag registry:

    curl -o registry.txt https://www.iana.org/assignments/language-subtag-registry/language-subtag-registry
    python3 tools/make_languages.py registry.txt > src/languages.tsv

The registry is BCP 47's: ISO 639's codes, ISO 15924's scripts and ISO 3166's countries, with their names in English. IANA
and the IETF dedicate it to the public domain (CC0 1.0, https://www.iana.org/help/licensing-terms). It names a language by
its two-letter code alone where it has one; the three-letter codes of the same languages, which eBible.org uses, are below."""

import re
import sys

# ISO 639-1's codes with ISO 639-2's (the terminology code, then the bibliographic one where it differs).
THREE = """aa aar, ab abk, ae ave, af afr, ak aka, am amh, an arg, ar ara, as asm, av ava, ay aym, az aze, ba bak, be bel,
bg bul, bi bis, bm bam, bn ben, bo bod tib, br bre, bs bos, ca cat, ce che, ch cha, co cos, cr cre, cs ces cze, cu chu,
cv chv, cy cym wel, da dan, de deu ger, dv div, dz dzo, ee ewe, el ell gre, en eng, eo epo, es spa, et est, eu eus baq,
fa fas per, ff ful, fi fin, fj fij, fo fao, fr fra fre, fy fry, ga gle, gd gla, gl glg, gn grn, gu guj, gv glv, ha hau,
he heb, hi hin, ho hmo, hr hrv, ht hat, hu hun, hy hye arm, hz her, ia ina, id ind, ie ile, ig ibo, ii iii, ik ipk, io ido,
is isl ice, it ita, iu iku, ja jpn, jv jav, ka kat geo, kg kon, ki kik, kj kua, kk kaz, kl kal, km khm, kn kan, ko kor,
kr kau, ks kas, ku kur, kv kom, kw cor, ky kir, la lat, lb ltz, lg lug, li lim, ln lin, lo lao, lt lit, lu lub, lv lav,
mg mlg, mh mah, mi mri mao, mk mkd mac, ml mal, mn mon, mr mar, ms msa may, mt mlt, my mya bur, na nau, nb nob, nd nde,
ne nep, ng ndo, nl nld dut, nn nno, no nor, nr nbl, nv nav, ny nya, oc oci, oj oji, om orm, or ori, os oss, pa pan, pi pli,
pl pol, ps pus, pt por, qu que, rm roh, rn run, ro ron rum, ru rus, rw kin, sa san, sc srd, sd snd, se sme, sg sag, sh hbs,
si sin, sk slk slo, sl slv, sm smo, sn sna, so som, sq sqi alb, sr srp, ss ssw, st sot, su sun, sv swe, sw swa, ta tam,
te tel, tg tgk, th tha, ti tir, tk tuk, tl tgl, tn tsn, to ton, tr tur, ts tso, tt tat, tw twi, ty tah, ug uig, uk ukr,
ur urd, uz uzb, ve ven, vi vie, vo vol, wa wln, wo wol, xh xho, yi yid, yo yor, za zha, zh zho chi, zu zul"""


def records(text):
    for block in text.split("%%\n")[1:]:
        record, field = {}, None
        for line in block.splitlines():
            if line.startswith("  ") and field:
                record[field][-1] += " " + line.strip()
            elif ":" in line:
                field, value = line.split(":", 1)
                record.setdefault(field, []).append(value.strip())
        yield record


def main(path):
    text = open(path, encoding="utf-8").read()
    print("# IANA's language subtag registry of " + re.match(r"File-Date: (\S+)", text)[1]
          + ", remade by tools/make_languages.py: the subtag, its name, and the subtag in its place now")
    out = []
    for record in records(text):
        kind = record["Type"][0]
        if kind not in ("language", "script", "region") or ".." in record["Subtag"][0]:
            continue
        # "Swahili (macrolanguage)": the registry's own distinction, no part of the name
        name = re.sub(r" \((macrolanguage|individual language)\)$", "", record["Description"][0])
        subtag = record["Subtag"][0]
        name = {"Hans": "Simplified", "Hant": "Traditional"}.get(subtag, name)   # "Han (Simplified variant)"
        # a two-letter code replaced by another for the same language ("iw", "he"); a longer one's is the language it was merged into
        now = record.get("Preferred-Value", [""])[0] if len(subtag) == 2 else ""
        out.append((subtag, name, now))
    known = {subtag: name for subtag, name, _ in out}
    for line in THREE.replace("\n", " ").split(","):
        two, *three = line.split()
        out += [(code, known[two], two) for code in three]
    # languages are in small letters, scripts and regions in capitals, so no two are alike
    assert len({row[0] for row in out}) == len(out)
    for row in sorted(out):
        print("\t".join(row).rstrip("\t"))


main(sys.argv[1])
