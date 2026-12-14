# Third-party licences of ebsword

ebsword is Logos Hub's (Apache-2.0). Wherever it is built in (eBiblia's native libraries for iOS and Android), it
statically links the Rust crates below and Rust's standard library. Where a crate is offered under several licences, eBiblia
takes the one named here; all are compatible with Apache-2.0. Versions are those in the workspace's `Cargo.lock`.

| Component | Version | Licence taken | Copyright |
|---|---|---|---|
| ebmodules | 0.3.0 | Apache-2.0 | Copyright (C) 2026 Logos Hub Ltd (eBiblia's own) |
| ebversification | 0.3.0 | Apache-2.0 | Copyright (C) 2026 Logos Hub Ltd (eBiblia's own; its tables SWORD's data) |
| zip | 9.9.0 | MIT | Copyright (c) 2014 Mathijs van de Nes |
| typed-path | 0.13.0 | MIT | Copyright (c) Chip Senkbeil |
| getrandom | 0.4.3 | MIT | Copyright (c) 2018-2026 The rust-random Project Developers |
| nix | 0.32.0 | MIT | Copyright (c) 2015 Carl Lerche + nix-rust Authors |
| libc | 0.2.191 | MIT | Copyright (c) The Rust Project Developers |
| bitflags | 2.13.2 | MIT | Copyright (c) 2014 The Rust Project Developers |
| zeroize | 1.9.2 | MIT | Copyright (c) 2018-2026 The RustCrypto Project Developers |
| constant_time_eq | 0.6.2 | MIT-0 | Cesar Eduardo Barros |
| indexmap | 2.14.2 | MIT | Copyright (c) 2016--2017 (the indexmap authors) |
| equivalent | 1.0.3 | MIT | Copyright (c) 2016--2023 (the equivalent authors) |
| unicode-segmentation | 1.14.0 | MIT (its Unicode data Unicode-3.0) | Copyright (c) 2015 The Rust Project Developers |
| hashbrown | 0.17.2 | MIT | Copyright (c) 2016 Amanieu d'Antras |
| serde | 1.0.229 | MIT | Erick Tryzelaar and David Tolnay (the crate's authors; its licence file names none) |
| serde_core | 1.0.229 | MIT | Erick Tryzelaar and David Tolnay (as serde) |
| serde_json | 1.0.154 | MIT | Erick Tryzelaar and David Tolnay (as serde) |
| itoa | 1.0.19 | MIT | David Tolnay (the crate's author; its licence file names none) |
| zmij | 1.0.23 | MIT | David Tolnay (the crate's author; its licence file names none) |
| memchr | 2.8.3 | MIT | Copyright (c) 2015 Andrew Gallant |
| flate2 | 1.1.11 | MIT | Copyright (c) 2014-2026 Alex Crichton |
| miniz_oxide | 0.9.1 | MIT | Copyright 2013-2014 RAD Game Tools and Valve Software; Copyright 2010-2014 Rich Geldreich and Tenacious Software LLC |
| crc32fast | 1.5.6 | MIT | Copyright (c) 2018 Sam Rijs, Alex Crichton and contributors |
| cfg-if | 1.0.5 | MIT | Copyright (c) 2014 Alex Crichton |
| simd-adler32 | 0.3.10 | MIT | Copyright (c) 2021 Marvin Countryman |
| adler2 | 2.0.1 | 0BSD | Copyright (C) Jonas Schievink |
| bzip2 | 0.6.1 | MIT | Copyright (c) 2014-2025 Alex Crichton and Contributors |
| libbz2-rs-sys | 0.2.7 | bzip2-1.0.6 | Copyright (C) 1996-2021 Julian R Seward; Copyright (C) 2019-2020 Federico Mena Quintero; Copyright (C) 2021 Micah Snyder; Copyright (C) 2024-2025 Trifecta Tech Foundation and contributors |
| lzma-rs | 0.3.0 | MIT | Copyright (c) 2017 - 2018 Guillaume Endignoux |
| crc | 3.4.0 | MIT | Copyright (c) 2017 crc-rs Developers |
| crc-catalog | 2.5.0 | MIT | Copyright (c) 2019 Akhil Velagapudi |
| byteorder | 1.5.0 | MIT | Copyright (c) 2015 Andrew Gallant |
| Rust standard library (core, alloc, std) | the toolchain's | MIT; its Unicode tables under Unicode-3.0 | The Rust Project Developers (see https://thanks.rust-lang.org) |

Used only while building, not linked in: serde_derive, zeroize_derive, syn, quote, proc-macro2, unicode-ident (procedural macros) and
cfg_aliases (a build script).

## MIT License

Applies to ebmodules, ebversification, unicode-segmentation, zip, typed-path, getrandom, nix, libc, bitflags, zeroize, indexmap,
equivalent, hashbrown, memchr, flate2, miniz_oxide, crc32fast, cfg-if, simd-adler32, bzip2, lzma-rs, crc, crc-catalog,
byteorder and Rust's standard library, with each one's copyright line above.

```
Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

## MIT No Attribution (MIT-0)

Applies to constant_time_eq (offered under CC0-1.0, MIT-0 or Apache-2.0; MIT-0 taken).

```
Permission is hereby granted, free of charge, to any person obtaining a
copy of this software and associated documentation files (the
"Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to
permit persons to whom the Software is furnished to do so.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS
OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## BSD Zero Clause License (0BSD)

Applies to adler2.

```
Copyright (C) Jonas Schievink <jonasschievink@gmail.com>

Permission to use, copy, modify, and/or distribute this software for
any purpose with or without fee is hereby granted.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN
AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT
OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
```

## The bzip2 licence (bzip2-1.0.6)

Applies to libbz2-rs-sys, a Rust translation of bzip2 and libbzip2.

```
The original program, "bzip2", the associated library "libbzip2", and all
documentation, are

Copyright (C) 1996-2021 Julian R Seward.
Copyright (C) 2019-2020 Federico Mena Quintero
Copyright (C) 2021 Micah Snyder

This Rust translation, "libbzip2-rs" is a derived work based on "bzip2" and
"libbzip2", and is Copyright (C) 2024-2025 Trifecta Tech Foundation and contributors

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:

1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.

2. The origin of this software must not be misrepresented; you must
   not claim that you wrote the original software.  If you use this
   software in a product, an acknowledgment in the product
   documentation would be appreciated but is not required.

3. Altered source versions must be plainly marked as such, and must
   not be misrepresented as being the original software.

4. The name of the author may not be used to endorse or promote
   products derived from this software without specific prior written
   permission.

THIS SOFTWARE IS PROVIDED BY THE AUTHOR ``AS IS'' AND ANY EXPRESS
OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED.  IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY
DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE
GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY,
WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Unicode License v3

Applies to the Unicode data in Rust's standard library.

```
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 1991-2024 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.
```
