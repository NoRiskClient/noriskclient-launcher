use norisk_share::{Quality, SourceId, Thumbnail};
use noriskclient_launcher_v3_lib::error::CommandError;
use noriskclient_launcher_v3_lib::voice::share::{data_url, joined_call, require_call_window, Reason, ShareSource, Standing};
use norisk_voice::call::CallMachine;
use norisk_voice::control::{CallMember, CallSnapshot, ServerControl, Sharer};
use serde_json::json;
use uuid::Uuid;

const ME: Uuid = Uuid::from_u128(1);
const FRIEND: Uuid = Uuid::from_u128(2);
const GROUP: Uuid = Uuid::from_u128(7);
const SHARING: Standing = Standing { is_enabled: true, is_joined: true, is_listed: true, is_sending: true, is_live: true };

fn call_with_sharers() -> CallMachine {
    let mut machine = CallMachine::default();
    machine.switch_account(ME);
    machine.call(vec![FRIEND]);
    machine.server(ServerControl::CallStarted { group: GROUP, invited: vec![FRIEND] });
    machine.server(ServerControl::CallState(CallSnapshot {
        group: GROUP,
        caller: ME,
        started_at: 1,
        members: [ME, FRIEND].map(|player| CallMember { player, muted: false, deafened: false }).to_vec(),
        ringing: vec![],
        sharers: [ME, FRIEND].map(|player| Sharer { player, watchers: vec![] }).to_vec(),
    }));
    machine
}

#[test]
fn switching_the_flag_off_ends_the_own_share_and_everything_watched() {
    let machine = call_with_sharers();
    assert_eq!(joined_call(&machine, true), Some((GROUP, vec![ME, FRIEND])));
    assert_eq!(joined_call(&machine, false), None, "nothing is left to watch");
    assert_eq!(SHARING.lost(Reason::Ended), None);
    let off = Standing { is_enabled: false, is_joined: false, ..SHARING };
    assert_eq!(off.lost(Reason::Ended), Some(Reason::Disabled));
    assert_eq!(Standing { is_sending: false, ..off }.lost(Reason::Ended), Some(Reason::Disabled), "a share still starting too");
}

#[test]
fn a_call_taken_over_elsewhere_leaves_nothing_shared_here() {
    let mut machine = call_with_sharers();
    machine.server(ServerControl::VoiceMoved("launcher".into()));
    assert_eq!(joined_call(&machine, true), None);
    assert_eq!(Standing { is_joined: false, ..SHARING }.lost(Reason::Ended), Some(Reason::Ended));
}

#[test]
fn a_reconnect_keeps_the_share() {
    let mut machine = call_with_sharers();
    machine.reconnected();
    assert_eq!(joined_call(&machine, true), Some((GROUP, vec![ME, FRIEND])));
}

#[test]
fn an_unlisted_share_is_lost_only_once_it_is_sending() {
    let unlisted = Standing { is_listed: false, ..SHARING };
    assert_eq!(Standing { is_sending: false, is_live: false, ..unlisted }.lost(Reason::Ended), None, "an older share's end does not hit the new one");
    assert_eq!(Standing { is_live: false, ..unlisted }.lost(Reason::Ended), Some(Reason::Unavailable));
    assert_eq!(unlisted.lost(Reason::Ended), Some(Reason::Ended));
    assert_eq!(unlisted.lost(Reason::ServerLost), Some(Reason::ServerLost));
}

#[test]
fn reasons_reach_the_ui_as_bare_keys() {
    let all = [Reason::Disabled, Reason::Platform, Reason::Capture, Reason::Encoder, Reason::Full, Reason::Gone, Reason::ServerLost, Reason::Unavailable, Reason::Ended];
    for reason in all {
        assert_eq!(serde_json::to_value(reason).unwrap(), json!(reason.key()));
        assert_eq!(CommandError::from(reason).message, reason.key());
    }
}

#[test]
fn server_reasons_the_ui_does_not_know_become_unavailable() {
    assert_eq!(Reason::of_server("full"), Reason::Full);
    assert_eq!(Reason::of_server("server_lost"), Reason::ServerLost);
    assert_eq!(Reason::of_server("unavailable"), Reason::Unavailable);
    assert_eq!(Reason::of_server("something new"), Reason::Unavailable);
}

#[test]
fn sources_tell_windows_screens_and_the_game_apart() {
    let listed = |id| ShareSource::from(norisk_share::ShareSource { id, title: "Some window".into(), width: 1, height: 1, own: false, primary: false });
    let game = listed(SourceId::Window { hwnd: 1, pid: 2, class: norisk_share::class_hash("GLFW30") });
    let other = listed(SourceId::Window { hwnd: 1, pid: 2, class: norisk_share::class_hash("Notepad") });
    let screen = listed(SourceId::Screen(7));
    assert_eq!(serde_json::to_value(&game).unwrap()["kind"], "window");
    assert!(game.is_minecraft && !other.is_minecraft && !screen.is_minecraft);
    assert_eq!(serde_json::to_value(&screen).unwrap(), json!({ "id": "screen:7", "kind": "screen", "title": "Some window", "isMinecraft": false }));
}

#[test]
fn quality_keys_round_trip() {
    for key in ["hd30", "fullHd30", "fullHd60"] {
        assert_eq!(Quality::parse(key).map(Quality::key), Some(key));
    }
    assert!(Quality::parse("4k").is_none());
}

#[test]
fn thumbnails_become_jpeg_data_urls() {
    let url = data_url(Thumbnail { width: 2, height: 2, rgba: vec![200; 16] }).unwrap();
    assert!(url.starts_with("data:image/jpeg;base64,/9j/"));
    assert!(data_url(Thumbnail { width: 2, height: 2, rgba: vec![0; 3] }).is_none());
}

#[test]
fn only_windows_that_show_calls_may_list_and_share_screens() {
    for window in ["main", "friends", "chat_0f3c9a1b"] {
        assert_eq!(require_call_window(window), Ok(()), "{window}");
    }
    for window in ["updater", "clip-overlay", "single_log_window_1", "signin", "friends_2", ""] {
        assert_eq!(require_call_window(window), Err(Reason::Unavailable), "{window}");
    }
}
