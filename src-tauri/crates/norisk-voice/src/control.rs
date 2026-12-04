use std::fmt;

use base64::Engine;
use uuid::Uuid;

use crate::wire::buf::{Put, Reader, Result};
use crate::wire::crypto::Secret;
use crate::wire::COMPAT_VERSION;

pub const GATEWAY_CHANNEL: &str = "nrc_voice:svc";

pub mod ch {
    pub const JOIN: &str = "nrc:join";
    pub const LEAVE: &str = "nrc:leave";
    pub const DENIED: &str = "nrc:denied";
    pub const REQUEST_SECRET: &str = "voicechat:request_secret";
    pub const SECRET: &str = "voicechat:secret";
    pub const ADD_GROUP: &str = "voicechat:add_group";
    pub const REMOVE_GROUP: &str = "voicechat:remove_group";
    pub const SET_GROUP: &str = "voicechat:set_group";
    pub const CREATE_GROUP: &str = "voicechat:create_group";
    pub const LEAVE_GROUP: &str = "voicechat:leave_group";
    pub const JOINED_GROUP: &str = "voicechat:joined_group";
}

const MAX_CHANNEL: usize = 64;
const MAX_TEXT: usize = 32767;
const MAX_GROUP_TEXT: usize = 24;
const PRIVATE_CALL_NAME: &str = "Call";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKind {
    Normal,
    Open,
    Isolated,
}

impl GroupKind {
    fn from_wire(v: i16) -> Self {
        match v {
            1 => Self::Open,
            2 => Self::Isolated,
            _ => Self::Normal,
        }
    }

    fn to_wire(self) -> i16 {
        match self {
            Self::Normal => 0,
            Self::Open => 1,
            Self::Isolated => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ClientControl<'a> {
    Join { name: &'a str },
    Leave,
    RequestSecret,
    CreateGroup { name: &'a str, password: Option<&'a str>, kind: GroupKind },
    SetGroup { group: Uuid, password: Option<&'a str> },
    LeaveGroup,
}

impl ClientControl<'_> {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(64);
        match self {
            Self::Join { name } => {
                out.put_string(ch::JOIN);
                out.put_string(name);
            }
            Self::Leave => out.put_string(ch::LEAVE),
            Self::RequestSecret => {
                out.put_string(ch::REQUEST_SECRET);
                out.put_i32(COMPAT_VERSION);
            }
            Self::CreateGroup { name, password, kind } => {
                out.put_string(ch::CREATE_GROUP);
                out.put_string(name);
                out.put_opt_string(*password);
                out.put_i16(kind.to_wire());
            }
            Self::SetGroup { group, password } => {
                out.put_string(ch::SET_GROUP);
                out.put_uuid(*group);
                out.put_opt_string(*password);
            }
            Self::LeaveGroup => out.put_string(ch::LEAVE_GROUP),
        }
        out
    }

    fn is_valid(&self) -> bool {
        match self {
            Self::Join { name } => valid_player_name(name),
            Self::CreateGroup { name, password, .. } => valid_group_text(name) && password.is_none_or(valid_group_text),
            _ => true,
        }
    }
}

fn valid_player_name(name: &str) -> bool {
    (1..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn valid_group_text(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else { return false };
    !first.is_whitespace() && !first.is_control() && text.chars().count() <= MAX_GROUP_TEXT && chars.all(|c| !c.is_control())
}

#[derive(Clone, PartialEq)]
pub struct SecretInfo {
    pub secret: Secret,
    pub port: i32,
    pub player: Uuid,
    pub codec: u8,
    pub mtu: i32,
    pub distance: f64,
    pub keep_alive_ms: i32,
    pub groups: bool,
    pub voice_host: String,
    pub allow_recording: bool,
}

impl SecretInfo {
    pub fn server_address(&self) -> String {
        let has_port = self.voice_host.rsplit_once(':').is_some_and(|(_, port)| port.parse::<u16>().is_ok());
        if has_port {
            self.voice_host.clone()
        } else {
            format!("{}:{}", self.voice_host, self.port)
        }
    }
}

impl fmt::Debug for SecretInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretInfo")
            .field("secret", &self.secret)
            .field("port", &self.port)
            .field("codec", &self.codec)
            .field("mtu", &self.mtu)
            .field("keep_alive_ms", &self.keep_alive_ms)
            .field("voice_host", &self.voice_host)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupInfo {
    pub id: Uuid,
    pub name: String,
    pub has_password: bool,
    pub persistent: bool,
    pub hidden: bool,
    pub kind: GroupKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServerControl {
    Secret(SecretInfo),
    JoinedGroup { group: Option<Uuid>, wrong_password: bool },
    AddGroup(GroupInfo),
    RemoveGroup(Uuid),
    Denied(String),
}

impl ServerControl {
    pub fn decode(body: &[u8]) -> Result<Option<Self>> {
        let mut r = Reader::new(body);
        Ok(Some(match r.string(MAX_CHANNEL)? {
            ch::SECRET => Self::Secret(SecretInfo {
                secret: Secret::new(r.array()?),
                port: r.i32()?,
                player: r.uuid()?,
                codec: r.u8()?,
                mtu: r.i32()?,
                distance: r.f64()?,
                keep_alive_ms: r.i32()?,
                groups: r.bool()?,
                voice_host: r.string(MAX_TEXT)?.to_owned(),
                allow_recording: r.bool()?,
            }),
            ch::JOINED_GROUP => Self::JoinedGroup { group: r.opt_uuid()?, wrong_password: r.bool()? },
            ch::ADD_GROUP => Self::AddGroup(GroupInfo {
                id: r.uuid()?,
                name: r.string(MAX_TEXT)?.to_owned(),
                has_password: r.bool()?,
                persistent: r.bool()?,
                hidden: r.bool()?,
                kind: GroupKind::from_wire(r.i16()?),
            }),
            ch::REMOVE_GROUP => Self::RemoveGroup(r.uuid()?),
            ch::DENIED => Self::Denied(r.string(MAX_TEXT)?.to_owned()),
            _ => return Ok(None),
        }))
    }
}

pub fn gateway_binary_frame(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(2 + GATEWAY_CHANNEL.len() + body.len());
    out.extend_from_slice(&(GATEWAY_CHANNEL.len() as u16).to_be_bytes());
    out.extend_from_slice(GATEWAY_CHANNEL.as_bytes());
    out.extend_from_slice(body);
    out
}

pub fn parse_gateway_text(text: &str) -> Option<Vec<u8>> {
    let payload = text.strip_prefix(GATEWAY_CHANNEL)?.strip_prefix(' ')?;
    base64::engine::general_purpose::STANDARD.decode(payload.trim_end()).ok()
}

pub fn decode_gateway_text(text: &str) -> Option<Result<Option<ServerControl>>> {
    parse_gateway_text(text).map(|body| ServerControl::decode(&body))
}

pub trait GatewayTransport: Send + Sync {
    fn send_binary(&self, frame: Vec<u8>) -> bool;
}

pub struct VoiceControl<'a, T: GatewayTransport + ?Sized> {
    transport: &'a T,
}

impl<'a, T: GatewayTransport + ?Sized> VoiceControl<'a, T> {
    pub fn new(transport: &'a T) -> Self {
        Self { transport }
    }

    pub fn send(&self, message: &ClientControl<'_>) -> bool {
        if !message.is_valid() {
            log::warn!("[Voice] Not sending invalid control frame");
            return false;
        }
        self.transport.send_binary(gateway_binary_frame(&message.encode()))
    }

    pub fn join(&self, name: &str) -> bool {
        self.send(&ClientControl::Join { name })
    }

    pub fn leave(&self) -> bool {
        self.send(&ClientControl::Leave)
    }

    pub fn request_secret(&self) -> bool {
        self.send(&ClientControl::RequestSecret)
    }

    pub fn start_private_call(&self, password: &str) -> bool {
        self.send(&ClientControl::CreateGroup { name: PRIVATE_CALL_NAME, password: Some(password), kind: GroupKind::Isolated })
    }

    pub fn join_group(&self, group: Uuid, password: Option<&str>) -> bool {
        self.send(&ClientControl::SetGroup { group, password })
    }

    pub fn leave_group(&self) -> bool {
        self.send(&ClientControl::LeaveGroup)
    }
}
