#![allow(dead_code)]

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce};
use uuid::Uuid;

pub const KEY: [u8; 16] = *b"0123456789abcdef";

pub struct ServerReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ServerReader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }
    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }
    pub fn take(&mut self, n: usize) -> &'a [u8] {
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        s
    }
    pub fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }
    pub fn i64(&mut self) -> i64 {
        i64::from_be_bytes(self.take(8).try_into().unwrap())
    }
    pub fn uuid(&mut self) -> Uuid {
        Uuid::from_u128(u128::from_be_bytes(self.take(16).try_into().unwrap()))
    }
    pub fn varint(&mut self) -> i32 {
        let mut value = 0u32;
        for i in 0..5 {
            let byte = self.u8();
            value |= u32::from(byte & 0x7F) << (7 * i);
            if byte & 0x80 == 0 {
                return value as i32;
            }
        }
        panic!("varint too long")
    }
    pub fn bytes(&mut self) -> &'a [u8] {
        let n = self.varint() as usize;
        self.take(n)
    }
}

pub fn varint(out: &mut Vec<u8>, v: i32) {
    let mut v = v as u32;
    while v >= 0x80 {
        out.push((v as u8 & 0x7F) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

pub fn server_open(key: &[u8; 16], sealed: &[u8]) -> Option<Vec<u8>> {
    let (iv, body) = sealed.split_at(12);
    Aes128Gcm::new_from_slice(key).unwrap().decrypt(Nonce::from_slice(iv), body).ok()
}

pub fn server_seal(key: &[u8; 16], iv: [u8; 12], plain: &[u8]) -> Vec<u8> {
    let mut out = iv.to_vec();
    out.extend(Aes128Gcm::new_from_slice(key).unwrap().encrypt(Nonce::from_slice(&iv), plain).unwrap());
    out
}

pub fn split_client(datagram: &[u8]) -> (Uuid, Vec<u8>) {
    let mut r = ServerReader::new(datagram);
    assert_eq!(r.u8(), 0xFF);
    let player = r.uuid();
    let sealed = r.bytes().to_vec();
    assert_eq!(r.remaining(), 0);
    (player, sealed)
}

pub fn open_client(key: &[u8; 16], datagram: &[u8]) -> (Uuid, Vec<u8>) {
    let (player, sealed) = split_client(datagram);
    (player, server_open(key, &sealed).expect("server decrypts"))
}

pub fn server_datagram(key: &[u8; 16], plain: &[u8]) -> Vec<u8> {
    let sealed = server_seal(key, rand::random(), plain);
    let mut out = vec![0xFF];
    varint(&mut out, sealed.len() as i32);
    out.extend(sealed);
    out
}

pub fn player_sound(sender: Uuid, data: &[u8], seq: i64, distance: f32, whisper: bool) -> Vec<u8> {
    let mut out = vec![0x02];
    out.extend(sender.as_u128().to_be_bytes());
    out.extend(sender.as_u128().to_be_bytes());
    varint(&mut out, data.len() as i32);
    out.extend(data);
    out.extend(seq.to_be_bytes());
    out.extend(distance.to_be_bytes());
    out.push(u8::from(whisper));
    out
}

pub fn group_sound(sender: Uuid, data: &[u8], seq: i64) -> Vec<u8> {
    let mut out = vec![0x03];
    out.extend(sender.as_u128().to_be_bytes());
    out.extend(sender.as_u128().to_be_bytes());
    varint(&mut out, data.len() as i32);
    out.extend(data);
    out.extend(seq.to_be_bytes());
    out.push(0);
    out
}

pub fn mc_string(out: &mut Vec<u8>, s: &str) {
    varint(out, s.len() as i32);
    out.extend(s.as_bytes());
}
