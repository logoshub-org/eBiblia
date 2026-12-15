// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Locked modules. A SWORD module whose conf has `CipherKey` is enciphered with the Sapphire II stream cipher (Michael Paul
//! Johnson, 1995, placed in the public domain), keyed with the bytes of the key as the conf gives it. Written from the
//! cipher's published description, and checked against modules SWORD's own tools enciphered with a known key.
//!
//! What is enciphered, as observed from SWORD's output (the cipher started afresh from the key each time; the index files
//! are never enciphered):
//!
//! - A compressed module (zText, zCom, zLD): each compressed block, as stored.
//! - An uncompressed Bible or commentary (RawText, RawCom): each entry. SWORD deciphers the entry's bytes with one zero
//!   byte after them, when that makes more than 2 bytes (a 1-byte entry is left as it is), and only then stops the text
//!   at its first zero byte; so the zero's deciphered byte follows the text. (SWORD's importers do not encipher an
//!   uncompressed module even when given a key; a module enciphered entry by entry was made to observe this.)
//! - An uncompressed dictionary (RawLD, RawLD4): each entry's text, after its key's line (the keys stay readable, for the
//!   search). SWORD stops the text at its first zero byte, then deciphers it when it is more than 2 bytes. A link
//!   (`@LINK`) is followed before deciphering, so the target's text is deciphered, not the link's.
//!
//! A module offered locked has `CipherKey=` with no value until the user enters the key they were given; the app keeps
//! that key in the conf, as SWORD does. Nothing here writes deciphered text anywhere: blocks are deciphered in memory.

/// The cipher's state once keyed. Each block is deciphered from a copy of it.
#[derive(Clone)]
pub struct Sapphire {
    cards: [u8; 256],
    rotor: u8,
    ratchet: u8,
    avalanche: u8,
    last_plain: u8,
    last_cipher: u8,
}

impl Sapphire {
    /// The cipher keyed with `key`, as SWORD keys it (the key's bytes; at most 255 are used). None for an empty key.
    pub fn new(key: &[u8]) -> Option<Sapphire> {
        let key = &key[..key.len().min(255)];
        if key.is_empty() {
            return None;
        }
        let mut s = Sapphire { cards: [0; 256], rotor: 0, ratchet: 0, avalanche: 0, last_plain: 0, last_cipher: 0 };
        for (i, c) in s.cards.iter_mut().enumerate() {
            *c = i as u8;
        }
        // shuffle the cards by the key
        let (mut rsum, mut keypos) = (0u8, 0usize);
        for i in (1..=255usize).rev() {
            let j = s.keyrand(i as u32, key, &mut rsum, &mut keypos) as usize;
            s.cards.swap(i, j);
        }
        s.rotor = s.cards[1];
        s.ratchet = s.cards[3];
        s.avalanche = s.cards[5];
        s.last_plain = s.cards[7];
        s.last_cipher = s.cards[rsum as usize];
        Some(s)
    }

    /// A number from 0 to `limit` drawn from the key and the cards (the key schedule's random source).
    fn keyrand(&self, limit: u32, key: &[u8], rsum: &mut u8, keypos: &mut usize) -> u8 {
        let mut mask = 1u32;
        while mask < limit {
            mask = (mask << 1) + 1;
        }
        let mut retries = 0;
        loop {
            *rsum = self.cards[*rsum as usize].wrapping_add(key[*keypos]);
            *keypos += 1;
            if *keypos >= key.len() {
                *keypos = 0;
                *rsum = rsum.wrapping_add(key.len() as u8);
            }
            let mut u = mask & *rsum as u32;
            retries += 1;
            if retries > 11 {
                u %= limit;
            }
            if u <= limit {
                return u as u8;
            }
        }
    }

    /// One byte deciphered.
    pub fn decrypt(&mut self, b: u8) -> u8 {
        let plain = self.step(b);
        self.last_plain = plain;
        self.last_cipher = b;
        plain
    }

    /// One byte enciphered (for the tests: to make a locked module the reader must open).
    pub fn encrypt(&mut self, b: u8) -> u8 {
        let cipher = self.step(b);
        self.last_plain = b;
        self.last_cipher = cipher;
        cipher
    }

    /// The state's advance and the keystream byte, combined with `b`.
    fn step(&mut self, b: u8) -> u8 {
        let c = &mut self.cards;
        self.ratchet = self.ratchet.wrapping_add(c[self.rotor as usize]);
        self.rotor = self.rotor.wrapping_add(1);
        let swap = c[self.last_cipher as usize];
        c[self.last_cipher as usize] = c[self.ratchet as usize];
        c[self.ratchet as usize] = c[self.last_plain as usize];
        c[self.last_plain as usize] = c[self.rotor as usize];
        c[self.rotor as usize] = swap;
        self.avalanche = self.avalanche.wrapping_add(c[swap as usize]);
        let a = c[c[self.ratchet as usize].wrapping_add(c[self.rotor as usize]) as usize];
        let inner = c[self.last_plain as usize]
            .wrapping_add(c[self.last_cipher as usize])
            .wrapping_add(c[self.avalanche as usize]);
        let bb = c[c[inner as usize] as usize];
        b ^ a ^ bb
    }

    /// `data` deciphered in place, from a fresh copy of the keyed state.
    pub fn decipher(&self, data: &mut [u8]) {
        let mut work = self.clone();
        for b in data {
            *b = work.decrypt(*b);
        }
    }

    /// `data` enciphered in place, from a fresh copy of the keyed state.
    pub fn encipher(&self, data: &mut [u8]) {
        let mut work = self.clone();
        for b in data {
            *b = work.encrypt(*b);
        }
    }
}

/// An uncompressed entry deciphered as SWORD deciphers it: its bytes and one zero byte, when that is more than 2 bytes.
pub(crate) fn decipher_entry(cipher: &Sapphire, entry: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(entry.len() + 1);
    buf.extend_from_slice(entry);
    buf.push(0);
    if buf.len() > 2 {
        cipher.decipher(&mut buf);
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let s = Sapphire::new(b"TestKey-123").unwrap();
        let plain = b"In the beginning God created the heaven and the earth.".to_vec();
        let mut data = plain.clone();
        s.encipher(&mut data);
        assert_ne!(data, plain);
        s.decipher(&mut data);
        assert_eq!(data, plain);
        assert!(Sapphire::new(b"").is_none());
    }
}
