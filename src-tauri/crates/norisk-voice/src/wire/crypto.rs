use std::fmt;

use aes_gcm::aead::{AeadInPlace, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce, Tag};

const IV: usize = 12;
const TAG: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Secret([u8; 16]);

impl Secret {
    pub fn new(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

pub struct Cipher(Aes128Gcm);

impl Cipher {
    pub fn new(secret: &Secret) -> Self {
        Self(Aes128Gcm::new(&secret.0.into()))
    }

    pub fn sealed_len(plain: usize) -> usize {
        IV + plain + TAG
    }

    pub fn seal(&self, plain: &[u8], out: &mut Vec<u8>) {
        let iv: [u8; IV] = rand::random();
        out.extend_from_slice(&iv);
        let start = out.len();
        out.extend_from_slice(plain);
        let tag = self
            .0
            .encrypt_in_place_detached(Nonce::from_slice(&iv), &[], &mut out[start..])
            .expect("gcm seal only fails on oversized input");
        out.extend_from_slice(&tag);
    }

    pub fn open<'a>(&self, data: &'a mut [u8]) -> Option<&'a [u8]> {
        if data.len() < IV + TAG {
            return None;
        }
        let (iv, rest) = data.split_at_mut(IV);
        let (body, tag) = rest.split_at_mut(rest.len() - TAG);
        self.0.decrypt_in_place_detached(Nonce::from_slice(iv), &[], body, Tag::from_slice(tag)).ok()?;
        Some(body)
    }
}
