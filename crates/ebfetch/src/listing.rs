// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A web server's listing of a folder (Apache's index, as crosswire.org serves it, or nginx's), read for a module's files
//! when its source has no package for it (`docs/SWORD-FORMAT.md` §10). Written from the servers' HTML.

/// One entry of a listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// As linked, without a folder's final `/`.
    pub name: String,
    pub folder: bool,
    /// As the listing gives it ("15K" is 15,360), 0 when it gives none.
    pub size: u64,
}

fn size_of(token: &str) -> Option<u64> {
    let (number, unit) = match token.char_indices().last()? {
        (i, c @ ('K' | 'M' | 'G')) => (&token[..i], c),
        _ => (token, ' '),
    };
    let value: f64 = number.parse().ok()?;
    let scale = match unit {
        'K' => 1024.0,
        'M' => 1024.0 * 1024.0,
        'G' => 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    Some((value * scale) as u64)
}

/// The files and folders a listing links to, in its order: links to sorting, to the parent folder or elsewhere left out.
pub fn entries(html: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find("<a href=\"") {
        rest = &rest[at + 9..];
        let Some(end) = rest.find('"') else { break };
        let target = &rest[..end];
        rest = &rest[end..];
        let usable = !target.is_empty()
            && !target.starts_with(['?', '/', '.', '#'])
            && !target.contains("://")
            && target.trim_end_matches('/').chars().all(|c| c != '/' && c != '?');
        if !usable {
            continue;
        }
        // the row's text after the link, up to the next link: the last thing in it that reads as a size
        let row_end = rest.find("<a href=\"").unwrap_or(rest.len());
        let row = &rest[..row_end];
        let after_link = row.find("</a>").map_or(row, |i| &row[i + 4..]);
        let mut text = String::new();
        let mut in_tag = false;
        for c in after_link.chars() {
            match c {
                '<' => in_tag = true,
                '>' => {
                    in_tag = false;
                    text.push(' ');
                }
                c if !in_tag => text.push(c),
                _ => {}
            }
        }
        let size = text.replace("&nbsp;", " ").split_whitespace().filter_map(size_of).next_back().unwrap_or(0);
        let folder = target.ends_with('/');
        let name = percent_decode(target.trim_end_matches('/'));
        out.push(Entry { name, folder, size });
    }
    out
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(b) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apache() {
        // crosswire.org's listing of en_eu's folder, 2026-12-02 (shortened)
        let html = r#"<table>
<tr><th valign="top"><img src="/icons/blank.gif" alt="[ICO]"></th><th><a href="?C=N;O=D">Name</a></th><th><a href="?C=M;O=A">Last modified</a></th><th><a href="?C=S;O=A">Size</a></th></tr>
<tr><td valign="top"><img src="/icons/back.gif" alt="[PARENTDIR]"></td><td><a href="/ftpmirror/pub/sword/raw/modules/lexdict/rawld/glossaries/">Parent Directory</a></td><td>&nbsp;</td><td align="right">  - </td><td>&nbsp;</td></tr>
<tr><td valign="top"><img src="/icons/unknown.gif" alt="[   ]"></td><td><a href="en_eu.dat">en_eu.dat</a></td><td align="right">2013-07-17 04:53  </td><td align="right"> 15K</td><td>&nbsp;</td></tr>
<tr><td valign="top"><img src="/icons/unknown.gif" alt="[   ]"></td><td><a href="en_eu.idx">en_eu.idx</a></td><td align="right">2013-07-17 04:53  </td><td align="right">5.2K</td><td>&nbsp;</td></tr>
<tr><td valign="top"><img src="/icons/folder.gif" alt="[DIR]"></td><td><a href="sub%20dir/">sub dir/</a></td><td align="right">2013-07-17 04:53  </td><td align="right">  - </td><td>&nbsp;</td></tr>
</table>"#;
        assert_eq!(
            entries(html),
            vec![
                Entry { name: "en_eu.dat".into(), folder: false, size: 15360 },
                Entry { name: "en_eu.idx".into(), folder: false, size: 5324 },
                Entry { name: "sub dir".into(), folder: true, size: 0 },
            ]
        );
    }

    #[test]
    fn nginx() {
        let html = "<html><body><h1>Index of /sword/</h1><hr><pre><a href=\"../\">../</a>\n\
                    <a href=\"mods.d/\">mods.d/</a>                                            17-Jul-2013 04:53       -\n\
                    <a href=\"mods.d.tar.gz\">mods.d.tar.gz</a>                             17-Jul-2013 04:53    207863\n\
                    </pre><hr></body></html>";
        assert_eq!(
            entries(html),
            vec![
                Entry { name: "mods.d".into(), folder: true, size: 0 },
                Entry { name: "mods.d.tar.gz".into(), folder: false, size: 207863 },
            ]
        );
    }
}
