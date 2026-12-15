// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Module versions compared as SWORD compares them (`docs/SWORD-FORMAT.md` §10, observed through SwordKit's install
//! manager): numbers between dots, each its leading integer after any white space ("1a" is 1, "abc" 0, "1-2" 1); where
//! one has more numbers and the rest are equal, it is the newer, even by zeros ("1.1.0" is newer than "1.1").

use std::cmp::Ordering;

fn leading_integer(part: &str) -> u64 {
    let digits: String = part.trim_start().chars().take_while(char::is_ascii_digit).collect();
    // a number too long for u64 counts as the largest (none is published)
    digits.parse().unwrap_or(if digits.is_empty() { 0 } else { u64::MAX })
}

/// `a` against `b`.
pub fn compare(a: &str, b: &str) -> Ordering {
    let a: Vec<u64> = a.split('.').map(leading_integer).collect();
    let b: Vec<u64> = b.split('.').map(leading_integer).collect();
    a.cmp(&b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_sword_compares_them() {
        // each against 1.1, as SwordKit's install manager showed them (SWORD-FORMAT.md §10)
        let newer =
            ["1.2", "1.10", "1.2.0", "1.2.1", "1.1.9", "1.2a", "1.3", "2", "1.2 ", "1.1.0", "1.1.0.1", "1.1.0.0.0"];
        let older = ["1.0", "0.9", "abc", "", "1,1", "1.0.99"];
        let same = ["1.1", "1.01", "01.1", "1.1a", " 1.1", "1.1-2"];
        for v in newer {
            assert_eq!(compare(v, "1.1"), Ordering::Greater, "{v:?}");
        }
        for v in older {
            assert_eq!(compare(v, "1.1"), Ordering::Less, "{v:?}");
        }
        for v in same {
            assert_eq!(compare(v, "1.1"), Ordering::Equal, "{v:?}");
        }
    }
}
