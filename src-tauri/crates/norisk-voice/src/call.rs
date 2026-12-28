use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use uuid::Uuid;

use crate::control::{CallEndReason, CallSnapshot, ClientControl, SecretInfo, ServerControl};

pub const DIAL_TIMEOUT: Duration = Duration::from_secs(10);
pub const ALONE_TIMEOUT: Duration = Duration::from_secs(3 * 60);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Link {
    #[default]
    Idle,
    Dialing,
    Joining(Uuid),
    InCall(Uuid),
    Moved { group: Uuid, to: String },
}

impl Link {
    pub fn group(&self) -> Option<Uuid> {
        match self {
            Self::Joining(group) | Self::InCall(group) | Self::Moved { group, .. } => Some(*group),
            Self::Idle | Self::Dialing => None,
        }
    }

    pub fn holds_voice(&self) -> bool {
        matches!(self, Self::Dialing | Self::Joining(_) | Self::InCall(_))
    }

    fn holds(&self, group: Uuid) -> bool {
        self.holds_voice() && self.group() == Some(group)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ring {
    pub group: Uuid,
    pub from: Uuid,
    pub from_name: Option<String>,
    pub ring_ms: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CallEffect {
    Join,
    RequestSecret,
    Call(Vec<Uuid>),
    CallChat(String),
    Accept(Uuid),
    JoinCall(Uuid),
    Decline(Uuid),
    Invite(Uuid, Vec<Uuid>),
    Status { muted: bool, deafened: bool },
    LeaveGroup,
    Leave,
    StartAudio(SecretInfo),
    StopAudio,
    Ended(CallEndReason),
    Missed(Ring),
    NoAnswer(Vec<Uuid>),
    Watch { id: u64, after: Duration },
}

impl CallEffect {
    pub fn request<'a>(&'a self, name: &'a str) -> Option<ClientControl<'a>> {
        Some(match self {
            Self::Join => ClientControl::Join { name },
            Self::RequestSecret => ClientControl::RequestSecret,
            Self::Call(players) => ClientControl::Call(players),
            Self::CallChat(chat) => ClientControl::CallChat(chat),
            Self::Accept(group) => ClientControl::CallAccept(*group),
            Self::JoinCall(group) => ClientControl::CallJoin(*group),
            Self::Decline(group) => ClientControl::CallDecline(*group),
            Self::Invite(group, players) => ClientControl::CallInvite { group: *group, players },
            Self::Status { muted, deafened } => ClientControl::VoiceStatus { muted: *muted, deafened: *deafened },
            Self::LeaveGroup => ClientControl::LeaveGroup,
            Self::Leave => ClientControl::Leave,
            Self::StartAudio(_) | Self::StopAudio | Self::Ended(_) | Self::Missed(_) | Self::NoAnswer(_) | Self::Watch { .. } => return None,
        })
    }
}

#[derive(Debug, Default)]
pub struct CallMachine {
    me: Uuid,
    link: Link,
    calls: BTreeMap<Uuid, CallSnapshot>,
    rings: BTreeMap<Uuid, Ring>,
    declined: BTreeSet<Uuid>,
    watch: u64,
    muted: bool,
    deafened: bool,
}

impl CallMachine {
    pub fn set_me(&mut self, me: Uuid) {
        self.me = me;
    }

    pub fn switch_account(&mut self, me: Uuid) -> Vec<CallEffect> {
        if self.me == me || self.me.is_nil() {
            self.me = me;
            return Vec::new();
        }
        let effects = self.disconnected();
        self.me = me;
        effects
    }

    pub fn disconnected(&mut self) -> Vec<CallEffect> {
        let held = self.link.holds_voice();
        self.link = Link::Idle;
        self.calls.clear();
        self.rings.clear();
        self.declined.clear();
        if held {
            vec![CallEffect::StopAudio]
        } else {
            Vec::new()
        }
    }

    pub fn me(&self) -> Uuid {
        self.me
    }

    pub fn link(&self) -> &Link {
        &self.link
    }

    pub fn status(&self) -> (bool, bool) {
        (self.muted || self.deafened, self.deafened)
    }

    pub fn calls(&self) -> impl Iterator<Item = &CallSnapshot> {
        self.calls.values()
    }

    pub fn current_call(&self) -> Option<&CallSnapshot> {
        self.link.group().and_then(|group| self.calls.get(&group))
    }

    pub fn rings(&self) -> Vec<&Ring> {
        self.rings.values().collect()
    }

    pub fn is_waiting_for_answer(&self) -> bool {
        self.current_call().is_some_and(|call| !call.ringing.is_empty() && call.members.iter().all(|m| m.player == self.me))
    }

    fn status_effect(&self) -> CallEffect {
        let (muted, deafened) = self.status();
        CallEffect::Status { muted, deafened }
    }

    fn connect(&mut self, link: Link, request: CallEffect) -> Vec<CallEffect> {
        let mut effects = if self.link.holds_voice() { vec![CallEffect::LeaveGroup] } else { vec![CallEffect::Join, CallEffect::RequestSecret] };
        effects.push(request);
        effects.push(self.status_effect());
        if link == Link::Dialing {
            effects.push(self.watch(DIAL_TIMEOUT));
        }
        self.link = link;
        effects
    }

    pub fn call(&mut self, mut players: Vec<Uuid>) -> Vec<CallEffect> {
        players.retain(|p| *p != self.me);
        if players.is_empty() {
            return Vec::new();
        }
        self.connect(Link::Dialing, CallEffect::Call(players))
    }

    pub fn call_chat(&mut self, chat: String) -> Vec<CallEffect> {
        self.connect(Link::Dialing, CallEffect::CallChat(chat))
    }

    pub fn join(&mut self, group: Uuid) -> Vec<CallEffect> {
        if self.link.holds(group) {
            return Vec::new();
        }
        let request = if self.rings.remove(&group).is_some() { CallEffect::Accept(group) } else { CallEffect::JoinCall(group) };
        self.connect(Link::Joining(group), request)
    }

    pub fn decline(&mut self, group: Uuid) -> Vec<CallEffect> {
        if self.rings.remove(&group).is_none() {
            return Vec::new();
        }
        self.declined.insert(group);
        vec![CallEffect::Decline(group)]
    }

    pub fn invite(&mut self, players: Vec<Uuid>) -> Vec<CallEffect> {
        match self.link {
            Link::InCall(group) if !players.is_empty() => vec![CallEffect::Invite(group, players)],
            _ => Vec::new(),
        }
    }

    pub fn hang_up(&mut self) -> Vec<CallEffect> {
        let held = self.link.holds_voice();
        self.link = Link::Idle;
        if held {
            vec![CallEffect::StopAudio, CallEffect::Leave]
        } else {
            Vec::new()
        }
    }

    fn watch(&mut self, after: Duration) -> CallEffect {
        self.watch += 1;
        CallEffect::Watch { id: self.watch, after }
    }

    pub fn watch_over(&mut self, id: u64) -> Vec<CallEffect> {
        if id != self.watch {
            Vec::new()
        } else if self.link == Link::Dialing {
            self.end(CallEndReason::NoResponse)
        } else if self.is_alone() {
            self.end(CallEndReason::Ended)
        } else {
            Vec::new()
        }
    }

    fn is_alone(&self) -> bool {
        matches!(self.link, Link::InCall(_)) && self.current_call().is_some_and(|call| call.ringing.is_empty() && call.members.iter().all(|m| m.player == self.me))
    }

    pub fn take_over(&mut self) -> Vec<CallEffect> {
        let Link::Moved { group, .. } = self.link else { return Vec::new() };
        self.watching_alone(|m| {
            m.link = Link::InCall(group);
            vec![CallEffect::Join, CallEffect::RequestSecret, m.status_effect()]
        })
    }

    fn watching_alone(&mut self, step: impl FnOnce(&mut Self) -> Vec<CallEffect>) -> Vec<CallEffect> {
        let was_alone = self.is_alone();
        let mut effects = step(self);
        if self.is_alone() && !was_alone {
            effects.push(self.watch(ALONE_TIMEOUT));
        }
        effects
    }

    pub fn set_muted(&mut self, muted: bool) -> Vec<CallEffect> {
        self.muted = muted;
        self.status_update()
    }

    pub fn set_deafened(&mut self, deafened: bool) -> Vec<CallEffect> {
        self.deafened = deafened;
        self.status_update()
    }

    fn status_update(&self) -> Vec<CallEffect> {
        if self.link.holds_voice() {
            vec![self.status_effect()]
        } else {
            Vec::new()
        }
    }

    pub fn reconnected(&mut self) -> Vec<CallEffect> {
        let current = self.link.group();
        self.calls.retain(|group, _| Some(*group) == current);
        self.rings.clear();
        self.declined.clear();
        if self.link.holds_voice() {
            vec![CallEffect::Join, CallEffect::RequestSecret, self.status_effect()]
        } else {
            Vec::new()
        }
    }

    pub fn server(&mut self, message: ServerControl) -> Vec<CallEffect> {
        self.watching_alone(|m| m.receive(message))
    }

    fn receive(&mut self, message: ServerControl) -> Vec<CallEffect> {
        match message {
            ServerControl::Secret(info) if self.link.holds_voice() => vec![CallEffect::StartAudio(info)],
            ServerControl::CallStarted { group, .. } => {
                if self.link == Link::Dialing {
                    self.link = Link::InCall(group);
                }
                Vec::new()
            }
            ServerControl::CallRing { group, from, from_name, ring_ms } => {
                self.declined.remove(&group);
                if !self.link.holds(group) {
                    self.rings.insert(group, Ring { group, from, from_name: Some(from_name), ring_ms });
                }
                Vec::new()
            }
            ServerControl::CallState(snapshot) => {
                let unanswered = self.gave_up_ringing(&snapshot);
                self.on_snapshot(snapshot);
                if unanswered.is_empty() { Vec::new() } else { vec![CallEffect::NoAnswer(unanswered)] }
            }
            ServerControl::JoinedGroup { group: Some(group), .. } => {
                if self.link == Link::Joining(group) {
                    self.link = Link::InCall(group);
                }
                Vec::new()
            }
            ServerControl::CallEnd { group, reason } => self.on_end(group, reason),
            ServerControl::VoiceMoved(to) => {
                if !self.link.holds_voice() {
                    return Vec::new();
                }
                self.link = match self.link.group() {
                    Some(group) => Link::Moved { group, to },
                    None => Link::Idle,
                };
                vec![CallEffect::StopAudio]
            }
            ServerControl::Denied(_) if self.link.holds_voice() => self.end(CallEndReason::Unavailable),
            _ => Vec::new(),
        }
    }

    fn gave_up_ringing(&self, next: &CallSnapshot) -> Vec<Uuid> {
        if !self.link.holds(next.group) {
            return Vec::new();
        }
        let rang = self.calls.get(&next.group).into_iter().flat_map(|call| &call.ringing).map(|r| r.player);
        rang.filter(|player| *player != self.me && !next.has_member(*player) && next.ringing.iter().all(|r| r.player != *player)).collect()
    }

    fn on_snapshot(&mut self, snapshot: CallSnapshot) {
        let group = snapshot.group;
        let member = snapshot.has_member(self.me);
        match self.link {
            Link::Dialing if member && snapshot.caller == self.me => self.link = Link::InCall(group),
            Link::Joining(joining) if member && joining == group => self.link = Link::InCall(group),
            _ => {}
        }
        let ring_left = snapshot.ringing.iter().find(|r| r.player == self.me).map(|r| r.ms_left);
        match ring_left {
            Some(ms_left) if !member && !self.declined.contains(&group) && !self.link.holds(group) => {
                let caller = snapshot.caller;
                self.rings.entry(group).or_insert(Ring { group, from: caller, from_name: None, ring_ms: ms_left });
            }
            _ => {
                self.rings.remove(&group);
            }
        }
        self.calls.insert(group, snapshot);
    }

    fn on_end(&mut self, group: Uuid, reason: CallEndReason) -> Vec<CallEffect> {
        let ours = if group.is_nil() { self.link == Link::Dialing } else { self.link.holds(group) };
        let missed = self.rings.remove(&group).filter(|_| matches!(reason, CallEndReason::Timeout | CallEndReason::Cancelled));
        let over = matches!(reason, CallEndReason::Ended | CallEndReason::Cancelled);
        if over {
            self.calls.remove(&group);
            self.declined.remove(&group);
            if matches!(&self.link, Link::Moved { group: parked, .. } if *parked == group) {
                self.link = Link::Idle;
            }
        }
        let refused = matches!(
            reason,
            CallEndReason::Unavailable | CallEndReason::Full | CallEndReason::NotAllowed | CallEndReason::RateLimited | CallEndReason::Other
        );
        if ours && (over || refused) {
            self.end(reason)
        } else if group.is_nil() {
            vec![CallEffect::Ended(reason)]
        } else {
            missed.map(CallEffect::Missed).into_iter().collect()
        }
    }

    fn end(&mut self, reason: CallEndReason) -> Vec<CallEffect> {
        self.link = Link::Idle;
        vec![CallEffect::StopAudio, CallEffect::Leave, CallEffect::Ended(reason)]
    }
}
