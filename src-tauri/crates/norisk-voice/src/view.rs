use std::collections::BTreeMap;

use serde::Serialize;
use uuid::Uuid;

use crate::audio::AudioDevice;
use crate::call::{CallMachine, Link, Ring};
use crate::control::CallSnapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VoicePhase {
    Idle,
    Dialing,
    Joining,
    InCall,
    Moved,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberView {
    pub uuid: Uuid,
    pub muted: bool,
    pub deafened: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RingingView {
    pub uuid: Uuid,
    pub ms_left: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallView {
    pub group: Uuid,
    pub caller: Uuid,
    pub started_at: i64,
    pub joined: bool,
    pub members: Vec<MemberView>,
    pub ringing: Vec<RingingView>,
    pub sharers: BTreeMap<Uuid, Vec<Uuid>>,
    pub shares: Vec<ShareView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShareView {
    pub sharer: Uuid,
    pub viewers: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RingView {
    pub group: Uuid,
    pub from: Uuid,
    pub from_name: Option<String>,
    pub ring_ms: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceView {
    pub me: Uuid,
    pub phase: VoicePhase,
    pub group: Option<Uuid>,
    pub moved_to: Option<String>,
    pub waiting: bool,
    pub calls: Vec<CallView>,
    pub rings: Vec<RingView>,
    pub audio_connected: bool,
    pub microphone: bool,
    pub muted: bool,
    pub deafened: bool,
}

impl CallView {
    fn of(call: &CallSnapshot, joined: Option<Uuid>) -> Self {
        Self {
            group: call.group,
            caller: call.caller,
            started_at: call.started_at,
            joined: joined == Some(call.group),
            members: call.members.iter().map(|m| MemberView { uuid: m.player, muted: m.muted, deafened: m.deafened }).collect(),
            ringing: call.ringing.iter().map(|r| RingingView { uuid: r.player, ms_left: r.ms_left }).collect(),
            sharers: call.sharers.iter().map(|s| (s.player, s.watchers.clone())).collect(),
            shares: call.sharers.iter().map(|s| ShareView { sharer: s.player, viewers: s.watchers.clone() }).collect(),
        }
    }
}

impl From<&Ring> for RingView {
    fn from(r: &Ring) -> Self {
        Self { group: r.group, from: r.from, from_name: r.from_name.clone(), ring_ms: r.ring_ms }
    }
}

impl VoiceView {
    pub fn of(machine: &CallMachine) -> Self {
        let link = machine.link();
        let phase = match link {
            Link::Idle => VoicePhase::Idle,
            Link::Dialing => VoicePhase::Dialing,
            Link::Joining(_) => VoicePhase::Joining,
            Link::InCall(_) => VoicePhase::InCall,
            Link::Moved { .. } => VoicePhase::Moved,
        };
        let group = link.group();
        let (muted, deafened) = machine.status();
        Self {
            me: machine.me(),
            phase,
            group,
            moved_to: match link {
                Link::Moved { to, .. } => Some(to.clone()),
                _ => None,
            },
            waiting: machine.is_waiting_for_answer(),
            calls: machine.calls().map(|call| CallView::of(call, group)).collect(),
            rings: machine.rings().into_iter().map(RingView::from).collect(),
            audio_connected: false,
            microphone: true,
            muted,
            deafened,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

impl From<AudioDevice> for VoiceDevice {
    fn from(d: AudioDevice) -> Self {
        Self { id: d.id, name: d.name, is_default: d.is_default }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceDevices {
    pub inputs: Vec<VoiceDevice>,
    pub outputs: Vec<VoiceDevice>,
    pub input: Option<String>,
    pub output: Option<String>,
}
