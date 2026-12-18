use std::fmt;

use base64::Engine;
use uuid::Uuid;

use crate::wire::buf::{Put, Reader, Result, WireError};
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
    pub const STATE: &str = "voicechat:state";
    pub const STATES: &str = "voicechat:states";
    pub const REMOVE_STATE: &str = "voicechat:remove_state";
    pub const VOICE_MOVED: &str = "nrc:voice_moved";
    pub const CALL: &str = "nrc:call";
    pub const CALL_CHAT: &str = "nrc:call_chat";
    pub const CALL_ACCEPT: &str = "nrc:call_accept";
    pub const CALL_JOIN: &str = "nrc:call_join";
    pub const CALL_INVITE: &str = "nrc:call_invite";
    pub const VOICE_STATUS: &str = "nrc:voice_status";
    pub const CALL_STATE: &str = "nrc:call_state";
    pub const CALL_DECLINE: &str = "nrc:call_decline";
    pub const CALL_STARTED: &str = "nrc:call_started";
    pub const CALL_RING: &str = "nrc:call_ring";
    pub const CALL_END: &str = "nrc:call_end";
    pub const SHARE_START: &str = "nrc:share_start";
    pub const SHARE_STOP: &str = "nrc:share_stop";
    pub const SHARE_WATCH: &str = "nrc:share_watch";
    pub const SHARE_TOKEN: &str = "nrc:share_token";
    pub const SHARE_ERROR: &str = "nrc:share_error";
    pub const CONTROL_ASK: &str = "nrc:ctl_ask";
    pub const CONTROL_GRANT: &str = "nrc:ctl_grant";
    pub const CONTROL_ACCEPT: &str = "nrc:ctl_accept";
    pub const CONTROL_DENY: &str = "nrc:ctl_deny";
    pub const CONTROL_DENIED: &str = "nrc:ctl_denied";
    pub const CONTROL_PERMS: &str = "nrc:ctl_perms";
    pub const CONTROL_END: &str = "nrc:ctl_end";
    pub const CONTROL_INPUT: &str = "nrc:ctl_input";
    pub const CONTROL_STATE: &str = "nrc:ctl_state";
}

const MAX_CHANNEL: usize = 64;
const MAX_TEXT: usize = 32767;
const MAX_GROUP_TEXT: usize = 24;
const MAX_NAME: usize = 16;
const MAX_STATES: usize = 4096;
pub const MAX_CALLEES: usize = 9;
pub const MAX_CALL_MEMBERS: usize = 10;
const CHAT_ID_LEN: usize = 24;
const MAX_SHARE_ROLE: usize = 16;
const MAX_SHARE_TEXT: usize = 4096;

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
    Call(&'a [Uuid]),
    CallChat(&'a str),
    CallAccept(Uuid),
    CallJoin(Uuid),
    CallDecline(Uuid),
    CallInvite { group: Uuid, players: &'a [Uuid] },
    VoiceStatus { muted: bool, deafened: bool },
    ShareStart(Uuid),
    ShareStop(Uuid),
    ShareWatch { group: Uuid, sharer: Uuid },
    ControlAsk { group: Uuid, sharer: Uuid },
    ControlGrant { group: Uuid, player: Uuid, perms: u16 },
    ControlAccept { group: Uuid, sharer: Uuid },
    ControlDeny { group: Uuid, player: Uuid },
    ControlPerms { group: Uuid, perms: u16 },
    ControlEnd { group: Uuid, sharer: Uuid },
    ControlInput { group: Uuid, sharer: Uuid, input: ControlInput },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ControlInput {
    pub keys: u32,
    pub yaw: i16,
    pub pitch: i16,
    pub stamp: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlState {
    pub group: Uuid,
    pub sharer: Uuid,
    pub controller: Option<Uuid>,
    pub perms: u16,
    pub active: bool,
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
            Self::Call(callees) => {
                out.put_string(ch::CALL);
                put_uuids(&mut out, callees);
            }
            Self::CallChat(chat) => {
                out.put_string(ch::CALL_CHAT);
                out.put_string(chat);
            }
            Self::CallAccept(group) => {
                out.put_string(ch::CALL_ACCEPT);
                out.put_uuid(*group);
            }
            Self::CallJoin(group) => {
                out.put_string(ch::CALL_JOIN);
                out.put_uuid(*group);
            }
            Self::CallDecline(group) => {
                out.put_string(ch::CALL_DECLINE);
                out.put_uuid(*group);
            }
            Self::CallInvite { group, players } => {
                out.put_string(ch::CALL_INVITE);
                out.put_uuid(*group);
                put_uuids(&mut out, players);
            }
            Self::VoiceStatus { muted, deafened } => {
                out.put_string(ch::VOICE_STATUS);
                out.put_bool(*muted);
                out.put_bool(*deafened);
            }
            Self::ShareStart(group) => {
                out.put_string(ch::SHARE_START);
                out.put_uuid(*group);
            }
            Self::ShareStop(group) => {
                out.put_string(ch::SHARE_STOP);
                out.put_uuid(*group);
            }
            Self::ShareWatch { group, sharer } => {
                out.put_string(ch::SHARE_WATCH);
                out.put_uuid(*group);
                out.put_uuid(*sharer);
            }
            Self::ControlAsk { group, sharer } => {
                out.put_string(ch::CONTROL_ASK);
                out.put_uuid(*group);
                out.put_uuid(*sharer);
            }
            Self::ControlGrant { group, player, perms } => {
                out.put_string(ch::CONTROL_GRANT);
                out.put_uuid(*group);
                out.put_uuid(*player);
                out.put_i16(*perms as i16);
            }
            Self::ControlAccept { group, sharer } => {
                out.put_string(ch::CONTROL_ACCEPT);
                out.put_uuid(*group);
                out.put_uuid(*sharer);
            }
            Self::ControlDeny { group, player } => {
                out.put_string(ch::CONTROL_DENY);
                out.put_uuid(*group);
                out.put_uuid(*player);
            }
            Self::ControlPerms { group, perms } => {
                out.put_string(ch::CONTROL_PERMS);
                out.put_uuid(*group);
                out.put_i16(*perms as i16);
            }
            Self::ControlEnd { group, sharer } => {
                out.put_string(ch::CONTROL_END);
                out.put_uuid(*group);
                out.put_uuid(*sharer);
            }
            Self::ControlInput { group, sharer, input } => {
                out.put_string(ch::CONTROL_INPUT);
                out.put_uuid(*group);
                out.put_uuid(*sharer);
                out.put_i32(input.keys as i32);
                out.put_i16(input.yaw);
                out.put_i16(input.pitch);
                out.put_i32(input.stamp);
            }
        }
        out
    }

    pub fn encode_valid(&self) -> Option<Vec<u8>> {
        if self.is_valid() {
            return Some(self.encode());
        }
        log::warn!("[Voice] Not sending invalid control frame");
        None
    }

    fn is_valid(&self) -> bool {
        match self {
            Self::Join { name } => valid_player_name(name),
            Self::CreateGroup { name, password, .. } => valid_group_text(name) && password.is_none_or(valid_group_text),
            Self::Call(players) | Self::CallInvite { players, .. } => (1..=MAX_CALLEES).contains(&players.len()),
            Self::CallChat(chat) => chat.len() == CHAT_ID_LEN && chat.bytes().all(|b| b.is_ascii_hexdigit()),
            _ => true,
        }
    }
}

fn put_uuids(out: &mut Vec<u8>, ids: &[Uuid]) {
    out.put_varint(ids.len() as i32);
    for id in ids {
        out.put_uuid(*id);
    }
}

fn valid_player_name(name: &str) -> bool {
    (1..=MAX_NAME).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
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
pub struct PlayerState {
    pub player: Uuid,
    pub name: String,
    pub disabled: bool,
    pub disconnected: bool,
    pub group: Option<Uuid>,
}

impl PlayerState {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        let (disabled, disconnected) = (r.bool()?, r.bool()?);
        Ok(Self { disabled, disconnected, player: r.uuid()?, name: r.string(MAX_TEXT)?.to_owned(), group: r.opt_uuid()? })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallEndReason {
    Answered,
    Declined,
    Timeout,
    Cancelled,
    Ended,
    Unavailable,
    NotAllowed,
    RateLimited,
    Full,
    NoResponse,
    Other,
}

impl CallEndReason {
    pub fn parse(reason: &str) -> Self {
        match reason {
            "answered" => Self::Answered,
            "declined" => Self::Declined,
            "timeout" => Self::Timeout,
            "cancelled" => Self::Cancelled,
            "ended" => Self::Ended,
            "unavailable" => Self::Unavailable,
            "not_allowed" => Self::NotAllowed,
            "rate_limited" => Self::RateLimited,
            "full" => Self::Full,
            "no_response" => Self::NoResponse,
            _ => Self::Other,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Answered => "answered",
            Self::Declined => "declined",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
            Self::Ended => "ended",
            Self::Unavailable => "unavailable",
            Self::NotAllowed => "not_allowed",
            Self::RateLimited => "rate_limited",
            Self::Full => "full",
            Self::NoResponse => "no_response",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallMember {
    pub player: Uuid,
    pub muted: bool,
    pub deafened: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ringing {
    pub player: Uuid,
    pub ms_left: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallSnapshot {
    pub group: Uuid,
    pub caller: Uuid,
    pub started_at: i64,
    pub members: Vec<CallMember>,
    pub ringing: Vec<Ringing>,
    pub sharers: Vec<Sharer>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sharer {
    pub player: Uuid,
    pub watchers: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareToken {
    pub group: Uuid,
    pub sharer: Uuid,
    pub role: String,
    pub token: String,
    pub url: String,
}

impl CallSnapshot {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        let (group, caller, started_at) = (r.uuid()?, r.uuid()?, r.i64()?);
        let count = r.varint()?;
        let members = read_list(count, MAX_CALL_MEMBERS, || Ok(CallMember { player: r.uuid()?, muted: r.bool()?, deafened: r.bool()? }))?;
        let count = r.varint()?;
        let ringing = read_list(count, MAX_CALL_MEMBERS, || Ok(Ringing { player: r.uuid()?, ms_left: r.i32()? }))?;
        let sharers = if r.remaining() == 0 { Vec::new() } else { Self::read_sharers(r)? };
        Ok(Self { group, caller, started_at, members, ringing, sharers })
    }

    fn read_sharers(r: &mut Reader<'_>) -> Result<Vec<Sharer>> {
        let count = r.varint()?;
        read_list(count, MAX_CALL_MEMBERS, || {
            let player = r.uuid()?;
            let count = r.varint()?;
            Ok(Sharer { player, watchers: read_list(count, MAX_CALL_MEMBERS, || r.uuid())? })
        })
    }

    pub fn has_member(&self, player: Uuid) -> bool {
        self.members.iter().any(|m| m.player == player)
    }

    pub fn is_ringing(&self, player: Uuid) -> bool {
        self.ringing.iter().any(|r| r.player == player)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServerControl {
    Secret(SecretInfo),
    JoinedGroup { group: Option<Uuid>, wrong_password: bool },
    AddGroup(GroupInfo),
    RemoveGroup(Uuid),
    Denied(String),
    States(Vec<PlayerState>),
    RemoveState(Uuid),
    VoiceMoved(String),
    CallStarted { group: Uuid, invited: Vec<Uuid> },
    CallRing { group: Uuid, from: Uuid, from_name: String, ring_ms: i32 },
    CallState(CallSnapshot),
    CallEnd { group: Uuid, reason: CallEndReason },
    ShareToken(ShareToken),
    ShareError { group: Uuid, reason: String },
    ControlAsk { group: Uuid, from: Uuid },
    ControlDenied { group: Uuid, sharer: Uuid },
    ControlState(ControlState),
    ControlInput { group: Uuid, from: Uuid, input: ControlInput },
}

fn read_list<T>(count: i32, max: usize, mut item: impl FnMut() -> Result<T>) -> Result<Vec<T>> {
    let count = usize::try_from(count).ok().filter(|n| *n <= max).ok_or(WireError::Invalid)?;
    (0..count).map(|_| item()).collect()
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
            ch::STATE => Self::States(vec![PlayerState::read(&mut r)?]),
            ch::STATES => {
                let count = r.i32()?;
                Self::States(read_list(count, MAX_STATES, || PlayerState::read(&mut r))?)
            }
            ch::REMOVE_STATE => Self::RemoveState(r.uuid()?),
            ch::VOICE_MOVED => Self::VoiceMoved(r.string(MAX_CHANNEL)?.to_owned()),
            ch::CALL_STARTED => {
                let group = r.uuid()?;
                let count = r.varint()?;
                Self::CallStarted { group, invited: read_list(count, MAX_CALLEES, || r.uuid())? }
            }
            ch::CALL_RING => Self::CallRing { group: r.uuid()?, from: r.uuid()?, from_name: r.string(MAX_NAME)?.to_owned(), ring_ms: r.i32()? },
            ch::CALL_STATE => Self::CallState(CallSnapshot::read(&mut r)?),
            ch::CALL_END => Self::CallEnd { group: r.uuid()?, reason: CallEndReason::parse(r.string(MAX_CHANNEL)?) },
            ch::SHARE_TOKEN => Self::ShareToken(ShareToken {
                group: r.uuid()?,
                sharer: r.uuid()?,
                role: r.string(MAX_SHARE_ROLE)?.to_owned(),
                token: r.string(MAX_SHARE_TEXT)?.to_owned(),
                url: r.string(MAX_SHARE_TEXT)?.to_owned(),
            }),
            ch::SHARE_ERROR => Self::ShareError { group: r.uuid()?, reason: r.string(MAX_SHARE_ROLE)?.to_owned() },
            ch::CONTROL_ASK => Self::ControlAsk { group: r.uuid()?, from: r.uuid()? },
            ch::CONTROL_DENIED => Self::ControlDenied { group: r.uuid()?, sharer: r.uuid()? },
            ch::CONTROL_STATE => Self::ControlState(ControlState {
                group: r.uuid()?,
                sharer: r.uuid()?,
                controller: r.opt_uuid()?,
                perms: r.i16()? as u16,
                active: r.bool()?,
            }),
            ch::CONTROL_INPUT => Self::ControlInput {
                group: r.uuid()?,
                from: r.uuid()?,
                input: ControlInput { keys: r.i32()? as u32, yaw: r.i16()?, pitch: r.i16()?, stamp: r.i32()? },
            },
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
        message.encode_valid().is_some_and(|body| self.transport.send_binary(gateway_binary_frame(&body)))
    }
}
