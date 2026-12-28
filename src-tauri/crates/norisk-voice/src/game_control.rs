use uuid::Uuid;

use crate::wire::buf::{Put, Reader, Result};

const ASK: &str = "nrc:ctl_ask";
const GRANT: &str = "nrc:ctl_grant";
const ACCEPT: &str = "nrc:ctl_accept";
const DENY: &str = "nrc:ctl_deny";
const DENIED: &str = "nrc:ctl_denied";
const PERMS: &str = "nrc:ctl_perms";
const END: &str = "nrc:ctl_end";
const INPUT: &str = "nrc:ctl_input";
const STATE: &str = "nrc:ctl_state";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ControlInput {
    pub keys: u32,
    pub yaw: i16,
    pub pitch: i16,
    pub stamp: i32,
}

impl ControlInput {
    fn encode(&self, out: &mut Vec<u8>) {
        out.put_i32(self.keys as i32);
        out.put_i16(self.yaw);
        out.put_i16(self.pitch);
        out.put_i32(self.stamp);
    }

    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { keys: r.i32()? as u32, yaw: r.i16()?, pitch: r.i16()?, stamp: r.i32()? })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameControl {
    Ask { group: Uuid, sharer: Uuid },
    Grant { group: Uuid, player: Uuid, perms: u16 },
    Accept { group: Uuid, sharer: Uuid },
    Deny { group: Uuid, player: Uuid },
    Perms { group: Uuid, perms: u16 },
    End { group: Uuid, sharer: Uuid },
    Input { group: Uuid, sharer: Uuid, input: ControlInput },
}

impl GameControl {
    pub(crate) fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Ask { group, sharer } => put_message(out, ASK, &[group, sharer]),
            Self::Grant { group, player, perms } => {
                put_message(out, GRANT, &[group, player]);
                out.put_i16(*perms as i16);
            }
            Self::Accept { group, sharer } => put_message(out, ACCEPT, &[group, sharer]),
            Self::Deny { group, player } => put_message(out, DENY, &[group, player]),
            Self::Perms { group, perms } => {
                put_message(out, PERMS, &[group]);
                out.put_i16(*perms as i16);
            }
            Self::End { group, sharer } => put_message(out, END, &[group, sharer]),
            Self::Input { group, sharer, input } => {
                put_message(out, INPUT, &[group, sharer]);
                input.encode(out);
            }
        }
    }
}

fn put_message(out: &mut Vec<u8>, channel: &str, ids: &[&Uuid]) {
    out.put_string(channel);
    for id in ids {
        out.put_uuid(**id);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameControlEvent {
    Ask { group: Uuid, from: Uuid },
    Denied { group: Uuid, sharer: Uuid },
    State { group: Uuid, sharer: Uuid, controller: Option<Uuid>, perms: u16, active: bool },
    Input { group: Uuid, from: Uuid, input: ControlInput },
}

impl GameControlEvent {
    pub(crate) fn decode(channel: &str, r: &mut Reader<'_>) -> Result<Option<Self>> {
        Ok(Some(match channel {
            ASK => Self::Ask { group: r.uuid()?, from: r.uuid()? },
            DENIED => Self::Denied { group: r.uuid()?, sharer: r.uuid()? },
            STATE => Self::State { group: r.uuid()?, sharer: r.uuid()?, controller: r.opt_uuid()?, perms: r.i16()? as u16, active: r.bool()? },
            INPUT => Self::Input { group: r.uuid()?, from: r.uuid()?, input: ControlInput::decode(r)? },
            _ => return Ok(None),
        }))
    }
}
