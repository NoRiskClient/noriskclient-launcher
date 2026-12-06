use uuid::Uuid;

use super::buf::{Put, Reader, Result, WireError};
use super::crypto::{Cipher, Secret};

pub const MAGIC: u8 = 0xFF;
pub const MAX_SEALED: usize = 2048;
pub const MAX_OPUS: usize = 1275;

pub mod id {
    pub const MIC: u8 = 0x01;
    pub const PLAYER_SOUND: u8 = 0x02;
    pub const GROUP_SOUND: u8 = 0x03;
    pub const AUTHENTICATE: u8 = 0x05;
    pub const AUTHENTICATE_ACK: u8 = 0x06;
    pub const PING: u8 = 0x07;
    pub const KEEP_ALIVE: u8 = 0x08;
    pub const CONNECTION_CHECK: u8 = 0x09;
    pub const CONNECTION_CHECK_ACK: u8 = 0x0A;
    pub const PLAYER_LIST: u8 = 0x0B;
}

const WHISPER_FLAG: u8 = 0x01;

#[derive(Debug, Clone, PartialEq)]
pub enum ClientPacket<'a> {
    Mic { data: &'a [u8], seq: i64, whispering: bool },
    Authenticate { player: Uuid, secret: Secret },
    Ping { id: Uuid, timestamp: i64 },
    KeepAlive,
    ConnectionCheck,
    PlayerList(&'a [Uuid]),
}

impl ClientPacket<'_> {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Mic { data, seq, whispering } => {
                out.put_u8(id::MIC);
                out.put_bytes(data);
                out.put_i64(*seq);
                out.put_bool(*whispering);
            }
            Self::Authenticate { player, secret } => {
                out.put_u8(id::AUTHENTICATE);
                out.put_uuid(*player);
                out.put_slice(secret.as_bytes());
            }
            Self::Ping { id, timestamp } => {
                out.put_u8(id::PING);
                out.put_uuid(*id);
                out.put_i64(*timestamp);
            }
            Self::KeepAlive => out.put_u8(id::KEEP_ALIVE),
            Self::ConnectionCheck => out.put_u8(id::CONNECTION_CHECK),
            Self::PlayerList(players) => {
                out.put_u8(id::PLAYER_LIST);
                out.put_varint(players.len() as i32);
                players.iter().for_each(|p| out.put_uuid(*p));
            }
        }
    }
}

pub fn encode_client(cipher: &Cipher, player: Uuid, packet: &ClientPacket<'_>) -> Vec<u8> {
    let mut plain = Vec::with_capacity(64);
    packet.encode(&mut plain);
    let mut out = Vec::with_capacity(1 + 16 + 3 + Cipher::sealed_len(plain.len()));
    out.put_u8(MAGIC);
    out.put_uuid(player);
    out.put_varint(Cipher::sealed_len(plain.len()) as i32);
    cipher.seal(&plain, &mut out);
    out
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServerPacket {
    PlayerSound { sender: Uuid, data: Vec<u8>, seq: i64, distance: f32, whispering: bool },
    GroupSound { sender: Uuid, data: Vec<u8>, seq: i64 },
    AuthenticateAck,
    Ping { id: Uuid, timestamp: i64 },
    KeepAlive,
    ConnectionCheckAck,
}

pub fn decode_server(cipher: &Cipher, datagram: &mut [u8]) -> Result<Option<ServerPacket>> {
    let range = {
        let mut r = Reader::new(datagram);
        if r.u8()? != MAGIC {
            return Err(WireError::Invalid);
        }
        let len = r.bytes(MAX_SEALED)?.len();
        let end = datagram.len() - r.remaining();
        end - len..end
    };
    let plain = cipher.open(&mut datagram[range]).ok_or(WireError::Crypto)?;
    decode_plain(plain)
}

fn decode_plain(plain: &[u8]) -> Result<Option<ServerPacket>> {
    let mut r = Reader::new(plain);
    Ok(Some(match r.u8()? {
        id::PLAYER_SOUND => {
            r.uuid()?;
            ServerPacket::PlayerSound {
                sender: r.uuid()?,
                data: r.bytes(MAX_OPUS)?.to_vec(),
                seq: r.i64()?,
                distance: r.f32()?,
                whispering: r.u8()? & WHISPER_FLAG != 0,
            }
        }
        id::GROUP_SOUND => {
            r.uuid()?;
            ServerPacket::GroupSound { sender: r.uuid()?, data: r.bytes(MAX_OPUS)?.to_vec(), seq: r.i64()? }
        }
        id::AUTHENTICATE_ACK => ServerPacket::AuthenticateAck,
        id::PING => ServerPacket::Ping { id: r.uuid()?, timestamp: r.i64()? },
        id::KEEP_ALIVE => ServerPacket::KeepAlive,
        id::CONNECTION_CHECK_ACK => ServerPacket::ConnectionCheckAck,
        _ => return Ok(None),
    }))
}
