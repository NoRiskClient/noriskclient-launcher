use std::fmt;

use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireError {
    Eof,
    VarInt,
    TooLong,
    Utf8,
    Invalid,
    Crypto,
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Eof => "unexpected end of data",
            Self::VarInt => "malformed varint",
            Self::TooLong => "length over limit",
            Self::Utf8 => "invalid utf-8",
            Self::Invalid => "invalid value",
            Self::Crypto => "decryption failed",
        })
    }
}

impl std::error::Error for WireError {}

pub type Result<T> = std::result::Result<T, WireError>;

pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).filter(|&end| end <= self.buf.len()).ok_or(WireError::Eof)?;
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into().expect("take returns N bytes"))
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn bool(&mut self) -> Result<bool> {
        Ok(self.u8()? != 0)
    }

    pub fn i16(&mut self) -> Result<i16> {
        Ok(i16::from_be_bytes(self.array()?))
    }

    pub fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.array()?))
    }

    pub fn i64(&mut self) -> Result<i64> {
        Ok(i64::from_be_bytes(self.array()?))
    }

    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_be_bytes(self.array()?))
    }

    pub fn f64(&mut self) -> Result<f64> {
        Ok(f64::from_be_bytes(self.array()?))
    }

    pub fn uuid(&mut self) -> Result<Uuid> {
        Ok(Uuid::from_u128(u128::from_be_bytes(self.array()?)))
    }

    pub fn opt_uuid(&mut self) -> Result<Option<Uuid>> {
        if self.bool()? {
            self.uuid().map(Some)
        } else {
            Ok(None)
        }
    }

    pub fn varint(&mut self) -> Result<i32> {
        let mut value = 0u32;
        for i in 0..5 {
            let byte = self.u8()?;
            value |= u32::from(byte & 0x7F) << (7 * i);
            if byte & 0x80 == 0 {
                return Ok(value as i32);
            }
        }
        Err(WireError::VarInt)
    }

    fn len(&mut self, max: usize) -> Result<usize> {
        let len = usize::try_from(self.varint()?).map_err(|_| WireError::Invalid)?;
        if len > max {
            return Err(WireError::TooLong);
        }
        Ok(len)
    }

    pub fn bytes(&mut self, max: usize) -> Result<&'a [u8]> {
        let len = self.len(max)?;
        self.take(len)
    }

    pub fn string(&mut self, max: usize) -> Result<&'a str> {
        let len = self.len(max * 3)?;
        let s = std::str::from_utf8(self.take(len)?).map_err(|_| WireError::Utf8)?;
        if s.encode_utf16().count() > max {
            return Err(WireError::TooLong);
        }
        Ok(s)
    }
}

pub trait Put {
    fn put_u8(&mut self, v: u8);
    fn put_slice(&mut self, v: &[u8]);

    fn put_bool(&mut self, v: bool) {
        self.put_u8(u8::from(v));
    }
    fn put_i16(&mut self, v: i16) {
        self.put_slice(&v.to_be_bytes());
    }
    fn put_i32(&mut self, v: i32) {
        self.put_slice(&v.to_be_bytes());
    }
    fn put_i64(&mut self, v: i64) {
        self.put_slice(&v.to_be_bytes());
    }
    fn put_uuid(&mut self, v: Uuid) {
        self.put_slice(&v.as_u128().to_be_bytes());
    }
    fn put_varint(&mut self, v: i32) {
        let mut v = v as u32;
        while v >= 0x80 {
            self.put_u8((v as u8 & 0x7F) | 0x80);
            v >>= 7;
        }
        self.put_u8(v as u8);
    }
    fn put_bytes(&mut self, v: &[u8]) {
        self.put_varint(v.len() as i32);
        self.put_slice(v);
    }
    fn put_string(&mut self, v: &str) {
        self.put_bytes(v.as_bytes());
    }
    fn put_opt_string(&mut self, v: Option<&str>) {
        self.put_bool(v.is_some());
        if let Some(v) = v {
            self.put_string(v);
        }
    }
}

impl Put for Vec<u8> {
    fn put_u8(&mut self, v: u8) {
        self.push(v);
    }
    fn put_slice(&mut self, v: &[u8]) {
        self.extend_from_slice(v);
    }
}
