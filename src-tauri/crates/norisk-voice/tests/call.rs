use norisk_voice::call::{CallEffect, CallMachine, Link, Ring, ALONE_TIMEOUT, DIAL_TIMEOUT};
use norisk_voice::control::{CallEndReason, CallMember, CallSnapshot, Ringing, SecretInfo, ServerControl};
use norisk_voice::wire::crypto::Secret;
use uuid::Uuid;

const ME: Uuid = Uuid::from_u128(1);
const FRIEND: Uuid = Uuid::from_u128(2);
const OTHER: Uuid = Uuid::from_u128(3);
const GROUP: Uuid = Uuid::from_u128(7);
const SECOND: Uuid = Uuid::from_u128(8);
const CHAT: &str = "65f0c0ffee0000000000abcd";

fn secret() -> SecretInfo {
    SecretInfo {
        secret: Secret::new([1; 16]),
        port: 5555,
        player: ME,
        codec: 0,
        mtu: 1024,
        distance: 48.0,
        keep_alive_ms: 1000,
        groups: true,
        voice_host: "voice.norisk.gg".into(),
        allow_recording: false,
    }
}

fn member(player: Uuid) -> CallMember {
    CallMember { player, muted: false, deafened: false }
}

fn snapshot(group: Uuid, caller: Uuid, members: &[Uuid], ringing: &[Uuid]) -> ServerControl {
    ServerControl::CallState(CallSnapshot {
        group,
        caller,
        started_at: 1_000,
        members: members.iter().copied().map(member).collect(),
        ringing: ringing.iter().map(|p| Ringing { player: *p, ms_left: 20_000 }).collect(),
        sharers: vec![],
    })
}

fn ring(group: Uuid) -> ServerControl {
    ServerControl::CallRing { group, from: FRIEND, from_name: "Alex".into(), ring_ms: 30_000 }
}

fn end(group: Uuid, reason: CallEndReason) -> ServerControl {
    ServerControl::CallEnd { group, reason }
}

fn machine() -> CallMachine {
    let mut m = CallMachine::default();
    m.set_me(ME);
    m
}

fn calling_friend() -> CallMachine {
    let mut m = machine();
    m.call_chat(CHAT.into());
    m.server(snapshot(GROUP, ME, &[ME], &[FRIEND]));
    m
}

fn in_call_with_friend() -> CallMachine {
    let mut m = calling_friend();
    m.server(snapshot(GROUP, ME, &[ME, FRIEND], &[]));
    m
}

fn ringing_me() -> CallMachine {
    let mut m = machine();
    m.server(ring(GROUP));
    m.server(snapshot(GROUP, FRIEND, &[FRIEND], &[ME]));
    m
}

fn status(muted: bool, deafened: bool) -> CallEffect {
    CallEffect::Status { muted, deafened }
}

#[test]
fn calling_a_chat_joins_voice_then_rings_the_chat() {
    let mut m = machine();
    assert_eq!(
        m.call_chat(CHAT.into()),
        vec![CallEffect::Join, CallEffect::RequestSecret, CallEffect::CallChat(CHAT.into()), status(false, false), CallEffect::Watch { id: 1, after: DIAL_TIMEOUT }]
    );
    assert_eq!(*m.link(), Link::Dialing);
}

#[test]
fn calling_friends_directly_sends_their_ids() {
    let mut m = machine();
    assert!(m.call(vec![FRIEND, OTHER]).contains(&CallEffect::Call(vec![FRIEND, OTHER])));
}

#[test]
fn the_first_snapshot_puts_the_caller_into_the_call_while_the_friend_rings() {
    let m = calling_friend();
    assert_eq!(*m.link(), Link::InCall(GROUP));
    assert_eq!(m.current_call().unwrap().ringing[0].player, FRIEND);
    assert!(m.is_waiting_for_answer());
}

#[test]
fn the_call_is_no_longer_waiting_once_someone_answers() {
    assert!(!in_call_with_friend().is_waiting_for_answer());
}

#[test]
fn call_started_also_assigns_the_group() {
    let mut m = machine();
    m.call(vec![FRIEND]);
    m.server(ServerControl::CallStarted { group: GROUP, invited: vec![FRIEND] });
    assert_eq!(*m.link(), Link::InCall(GROUP));
}

#[test]
fn the_secret_starts_audio_only_while_linked_to_a_call() {
    let mut idle = machine();
    assert!(idle.server(ServerControl::Secret(secret())).is_empty());
    let mut m = machine();
    m.call_chat(CHAT.into());
    assert_eq!(m.server(ServerControl::Secret(secret())), vec![CallEffect::StartAudio(secret())]);
}

#[test]
fn a_refused_call_releases_voice_and_reports_why() {
    let mut m = machine();
    m.call_chat(CHAT.into());
    assert_eq!(
        m.server(end(Uuid::nil(), CallEndReason::NotAllowed)),
        vec![CallEffect::StopAudio, CallEffect::Leave, CallEffect::Ended(CallEndReason::NotAllowed)]
    );
    assert_eq!(*m.link(), Link::Idle);
}

#[test]
fn a_rate_limited_invite_keeps_the_call() {
    let mut m = in_call_with_friend();
    assert_eq!(m.server(end(Uuid::nil(), CallEndReason::RateLimited)), vec![CallEffect::Ended(CallEndReason::RateLimited)]);
    assert_eq!(*m.link(), Link::InCall(GROUP));
}

#[test]
fn a_ring_shows_who_calls_with_the_snapshot_behind_it() {
    let m = ringing_me();
    assert_eq!(m.rings(), vec![&Ring { group: GROUP, from: FRIEND, from_name: Some("Alex".into()), ring_ms: 30_000 }]);
    assert_eq!(m.calls().count(), 1);
    assert_eq!(*m.link(), Link::Idle);
}

#[test]
fn a_snapshot_alone_is_enough_to_ring() {
    let mut m = machine();
    m.server(snapshot(GROUP, FRIEND, &[FRIEND], &[ME]));
    assert_eq!(m.rings()[0].from, FRIEND);
    assert_eq!(m.rings()[0].from_name, None);
}

#[test]
fn accepting_joins_voice_then_the_call_and_stops_ringing() {
    let mut m = ringing_me();
    assert_eq!(m.join(GROUP), vec![CallEffect::Join, CallEffect::RequestSecret, CallEffect::Accept(GROUP), status(false, false)]);
    assert!(m.rings().is_empty());
    assert_eq!(*m.link(), Link::Joining(GROUP));
    m.server(snapshot(GROUP, FRIEND, &[FRIEND, ME], &[]));
    assert_eq!(*m.link(), Link::InCall(GROUP));
}

#[test]
fn joining_an_ongoing_call_without_a_ring_uses_join() {
    let mut m = machine();
    m.server(snapshot(GROUP, FRIEND, &[FRIEND], &[]));
    assert!(m.join(GROUP).contains(&CallEffect::JoinCall(GROUP)));
}

#[test]
fn joined_group_confirms_the_join_too() {
    let mut m = ringing_me();
    m.join(GROUP);
    m.server(ServerControl::JoinedGroup { group: Some(GROUP), wrong_password: false });
    assert_eq!(*m.link(), Link::InCall(GROUP));
}

#[test]
fn declining_needs_no_voice_and_keeps_the_call_joinable() {
    let mut m = ringing_me();
    assert_eq!(m.decline(GROUP), vec![CallEffect::Decline(GROUP)]);
    assert!(m.rings().is_empty());
    assert_eq!(m.calls().count(), 1);
}

#[test]
fn a_ring_stays_declined_until_the_server_rings_again() {
    let mut m = ringing_me();
    m.decline(GROUP);
    m.server(snapshot(GROUP, FRIEND, &[FRIEND], &[ME]));
    assert!(m.rings().is_empty());
    m.server(ring(GROUP));
    assert_eq!(m.rings().len(), 1);
}

#[test]
fn ringing_stops_quietly_when_answered_or_declined_elsewhere() {
    for reason in [CallEndReason::Answered, CallEndReason::Declined] {
        let mut m = ringing_me();
        assert!(m.server(end(GROUP, reason)).is_empty());
        assert!(m.rings().is_empty());
        assert_eq!(m.calls().count(), 1);
    }
}

#[test]
fn a_ring_nobody_picked_up_is_a_missed_call() {
    for reason in [CallEndReason::Timeout, CallEndReason::Cancelled] {
        let mut m = ringing_me();
        let effects = m.server(end(GROUP, reason));
        assert!(matches!(&effects[..], [CallEffect::Missed(ring)] if ring.from == FRIEND));
        assert!(m.server(end(GROUP, reason)).is_empty());
    }
}

#[test]
fn a_call_i_declined_is_not_missed() {
    let mut m = ringing_me();
    m.decline(GROUP);
    assert!(m.server(end(GROUP, CallEndReason::Cancelled)).is_empty());
}

#[test]
fn the_caller_hears_who_did_not_pick_up() {
    let mut m = calling_friend();
    assert!(m.server(snapshot(GROUP, ME, &[ME], &[FRIEND])).is_empty());
    assert!(m.server(snapshot(GROUP, ME, &[ME], &[])).contains(&CallEffect::NoAnswer(vec![FRIEND])));
    assert!(m.server(snapshot(GROUP, ME, &[ME], &[])).is_empty());
}

#[test]
fn an_answer_or_hanging_up_is_not_a_missing_answer() {
    let mut m = calling_friend();
    assert!(m.server(snapshot(GROUP, ME, &[ME, FRIEND], &[])).is_empty());
    let mut left = calling_friend();
    left.hang_up();
    assert!(left.server(snapshot(GROUP, ME, &[], &[])).is_empty());
}

#[test]
fn my_own_ring_running_out_while_i_join_is_not_a_missing_answer() {
    let mut m = ringing_me();
    m.server(snapshot(GROUP, FRIEND, &[FRIEND], &[ME]));
    m.join(GROUP);
    assert!(m.server(snapshot(GROUP, FRIEND, &[FRIEND], &[])).is_empty());
}

#[test]
fn a_call_that_ended_disappears() {
    for reason in [CallEndReason::Ended, CallEndReason::Cancelled] {
        let mut m = ringing_me();
        m.server(end(GROUP, reason));
        assert!(m.rings().is_empty());
        assert_eq!(m.calls().count(), 0);
    }
}

#[test]
fn a_busy_user_still_gets_rung_and_can_switch_calls() {
    let mut m = in_call_with_friend();
    m.server(ServerControl::CallRing { group: SECOND, from: OTHER, from_name: "Sam".into(), ring_ms: 30_000 });
    assert_eq!(m.rings()[0].group, SECOND);
    assert_eq!(m.join(SECOND), vec![CallEffect::LeaveGroup, CallEffect::Accept(SECOND), status(false, false)]);
    assert_eq!(*m.link(), Link::Joining(SECOND));
}

#[test]
fn calling_from_another_call_switches_without_reconnecting_voice() {
    let mut m = in_call_with_friend();
    assert_eq!(m.call(vec![OTHER]), vec![CallEffect::LeaveGroup, CallEffect::Call(vec![OTHER]), status(false, false), CallEffect::Watch { id: 2, after: DIAL_TIMEOUT }]);
    assert_eq!(*m.link(), Link::Dialing);
}

#[test]
fn joining_the_call_you_are_in_does_nothing() {
    let mut m = in_call_with_friend();
    assert!(m.join(GROUP).is_empty());
}

#[test]
fn hanging_up_leaves_but_the_call_stays_ongoing_for_the_others() {
    let mut m = in_call_with_friend();
    assert_eq!(m.hang_up(), vec![CallEffect::StopAudio, CallEffect::Leave]);
    assert_eq!(*m.link(), Link::Idle);
    m.server(snapshot(GROUP, ME, &[FRIEND], &[]));
    assert_eq!(m.calls().map(|c| c.group).collect::<Vec<_>>(), vec![GROUP]);
}

#[test]
fn hanging_up_when_idle_does_nothing() {
    assert!(machine().hang_up().is_empty());
}

#[test]
fn inviting_rings_more_friends_into_the_current_call() {
    let mut m = in_call_with_friend();
    assert_eq!(m.invite(vec![OTHER]), vec![CallEffect::Invite(GROUP, vec![OTHER])]);
    assert!(machine().invite(vec![OTHER]).is_empty());
}

#[test]
fn deafening_also_mutes_and_both_are_sent_while_in_a_call_and_remembered_otherwise() {
    let mut idle = machine();
    assert!(idle.set_muted(true).is_empty());
    assert!(idle.call_chat(CHAT.into()).contains(&status(true, false)));
    let mut m = in_call_with_friend();
    assert_eq!(m.set_deafened(true), vec![status(true, true)]);
    assert_eq!(m.status(), (true, true));
}

#[test]
fn the_snapshot_is_the_truth_for_members_and_their_status() {
    let mut m = in_call_with_friend();
    m.server(ServerControl::CallState(CallSnapshot {
        group: GROUP,
        caller: ME,
        started_at: 1_000,
        members: vec![member(ME), CallMember { player: FRIEND, muted: true, deafened: true }],
        ringing: vec![],
        sharers: vec![],
    }));
    assert!(m.current_call().unwrap().members[1].deafened);
}

#[test]
fn the_call_ending_under_us_releases_voice() {
    let mut m = in_call_with_friend();
    assert_eq!(m.server(end(GROUP, CallEndReason::Ended)), vec![CallEffect::StopAudio, CallEffect::Leave, CallEffect::Ended(CallEndReason::Ended)]);
    assert_eq!(m.calls().count(), 0);
}

#[test]
fn a_full_call_refuses_the_join() {
    let mut m = machine();
    m.server(snapshot(GROUP, FRIEND, &[FRIEND], &[]));
    m.join(GROUP);
    assert_eq!(m.server(end(GROUP, CallEndReason::Full)), vec![CallEffect::StopAudio, CallEffect::Leave, CallEffect::Ended(CallEndReason::Full)]);
    assert_eq!(*m.link(), Link::Idle);
}

#[test]
fn the_end_of_another_call_leaves_ours_alone() {
    let mut m = in_call_with_friend();
    assert!(m.server(end(SECOND, CallEndReason::Ended)).is_empty());
    assert_eq!(*m.link(), Link::InCall(GROUP));
}

#[test]
fn voice_moving_away_parks_the_call_until_taken_over() {
    let mut m = in_call_with_friend();
    assert_eq!(m.server(ServerControl::VoiceMoved("game".into())), vec![CallEffect::StopAudio]);
    assert_eq!(*m.link(), Link::Moved { group: GROUP, to: "game".into() });
    assert_eq!(m.take_over(), vec![CallEffect::Join, CallEffect::RequestSecret, status(false, false)]);
    assert_eq!(*m.link(), Link::InCall(GROUP));
}

#[test]
fn hanging_up_a_parked_call_does_not_touch_the_other_device() {
    let mut m = in_call_with_friend();
    m.server(ServerControl::VoiceMoved("game".into()));
    assert!(m.hang_up().is_empty());
    assert_eq!(*m.link(), Link::Idle);
}

#[test]
fn take_over_without_a_parked_call_does_nothing() {
    assert!(machine().take_over().is_empty());
}

#[test]
fn a_live_reconnect_rejoins_voice_and_asks_for_a_new_secret() {
    let mut m = in_call_with_friend();
    m.set_muted(true);
    assert_eq!(m.reconnected(), vec![CallEffect::Join, CallEffect::RequestSecret, status(true, false)]);
    assert_eq!(*m.link(), Link::InCall(GROUP));
    assert!(m.current_call().is_some());
}

#[test]
fn a_reconnect_drops_snapshots_that_may_have_ended_meanwhile() {
    let mut m = ringing_me();
    assert!(m.reconnected().is_empty());
    assert_eq!(m.calls().count(), 0);
    assert!(m.rings().is_empty());
}

#[test]
fn a_denied_session_ends_the_call() {
    let mut m = in_call_with_friend();
    assert_eq!(
        m.server(ServerControl::Denied("banned".into())),
        vec![CallEffect::StopAudio, CallEffect::Leave, CallEffect::Ended(CallEndReason::Unavailable)]
    );
}

#[test]
fn a_dial_the_server_never_answers_ends_after_the_watch() {
    let mut m = machine();
    m.call_chat(CHAT.into());
    assert_eq!(m.watch_over(1), vec![CallEffect::StopAudio, CallEffect::Leave, CallEffect::Ended(CallEndReason::NoResponse)]);
    assert_eq!(*m.link(), Link::Idle);
}

#[test]
fn an_answered_or_replaced_dial_ignores_its_old_watch() {
    let answered = &mut calling_friend();
    assert!(answered.watch_over(1).is_empty());
    let mut redialed = machine();
    redialed.call_chat(CHAT.into());
    redialed.call(vec![OTHER]);
    assert!(redialed.watch_over(1).is_empty());
    assert_eq!(*redialed.link(), Link::Dialing);
}

#[test]
fn calling_someone_else_while_dialing_replaces_the_dial() {
    let mut m = machine();
    m.call_chat(CHAT.into());
    assert_eq!(m.call(vec![OTHER]), vec![CallEffect::LeaveGroup, CallEffect::Call(vec![OTHER]), status(false, false), CallEffect::Watch { id: 2, after: DIAL_TIMEOUT }]);
}

#[test]
fn undeafening_restores_the_earlier_mute_choice() {
    let mut m = in_call_with_friend();
    m.set_deafened(true);
    assert_eq!(m.set_deafened(false), vec![status(false, false)]);
    m.set_muted(true);
    m.set_deafened(true);
    assert_eq!(m.set_deafened(false), vec![status(true, false)]);
}

#[test]
fn calling_yourself_is_dropped() {
    let mut m = machine();
    assert!(m.call(vec![ME]).is_empty());
    assert!(m.call(vec![ME, FRIEND]).contains(&CallEffect::Call(vec![FRIEND])));
}

#[test]
fn calling_while_voice_runs_in_the_game_takes_voice_back() {
    let mut m = in_call_with_friend();
    m.server(ServerControl::VoiceMoved("game".into()));
    assert_eq!(
        m.call(vec![OTHER]),
        vec![CallEffect::Join, CallEffect::RequestSecret, CallEffect::Call(vec![OTHER]), status(false, false), CallEffect::Watch { id: 2, after: DIAL_TIMEOUT }]
    );
}

#[test]
fn switching_accounts_drops_the_old_calls_and_audio() {
    let mut m = in_call_with_friend();
    m.set_muted(true);
    assert_eq!(m.switch_account(OTHER), vec![CallEffect::StopAudio]);
    assert_eq!(*m.link(), Link::Idle);
    assert_eq!(m.calls().count(), 0);
    assert_eq!(m.status(), (true, false));
    assert!(m.reconnected().is_empty());
}

#[test]
fn the_same_account_keeps_everything() {
    let mut m = in_call_with_friend();
    assert!(m.switch_account(ME).is_empty());
    assert_eq!(*m.link(), Link::InCall(GROUP));
}

#[test]
fn going_offline_releases_voice_without_frames() {
    let mut m = in_call_with_friend();
    assert_eq!(m.disconnected(), vec![CallEffect::StopAudio]);
    assert_eq!(*m.link(), Link::Idle);
    assert!(machine().disconnected().is_empty());
}

#[test]
fn the_last_one_in_a_call_stays_for_a_while_and_then_hangs_up() {
    let mut m = in_call_with_friend();
    let watch = m.server(snapshot(GROUP, ME, &[ME], &[]));
    assert_eq!(watch, [CallEffect::Watch { id: 2, after: ALONE_TIMEOUT }]);
    assert!(m.server(snapshot(GROUP, ME, &[ME], &[])).is_empty(), "the same wait goes on");
    assert_eq!(m.watch_over(2), [CallEffect::StopAudio, CallEffect::Leave, CallEffect::Ended(CallEndReason::Ended)]);
}

#[test]
fn company_stops_the_wait_and_leaving_again_starts_a_new_one() {
    let mut m = in_call_with_friend();
    m.server(snapshot(GROUP, ME, &[ME], &[]));
    m.server(snapshot(GROUP, ME, &[ME], &[FRIEND]));
    assert!(m.watch_over(2).is_empty());
    assert_eq!(m.server(snapshot(GROUP, ME, &[ME], &[])), [CallEffect::NoAnswer(vec![FRIEND]), CallEffect::Watch { id: 3, after: ALONE_TIMEOUT }]);
    assert!(m.watch_over(2).is_empty(), "the first wait is over");
    assert_eq!(*m.link(), Link::InCall(GROUP));
}

fn waits_for_company(effects: &[CallEffect]) -> bool {
    effects.iter().any(|effect| matches!(effect, CallEffect::Watch { after, .. } if *after == ALONE_TIMEOUT))
}

#[test]
fn joining_a_call_where_nobody_is_left_hangs_up_after_a_while() {
    for known in [ME, FRIEND] {
        let mut m = machine();
        m.server(snapshot(GROUP, FRIEND, &[known], &[]));
        m.join(GROUP);
        assert!(waits_for_company(&m.server(snapshot(GROUP, FRIEND, &[ME], &[]))));
    }
}

#[test]
fn taking_over_a_call_where_nobody_is_left_hangs_up_after_a_while() {
    let mut m = in_call_with_friend();
    m.server(ServerControl::VoiceMoved("game".into()));
    m.server(snapshot(GROUP, FRIEND, &[ME], &[]));
    assert!(waits_for_company(&m.take_over()));
}
