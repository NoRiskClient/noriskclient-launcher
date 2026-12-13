use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use nrc_voice::runtime::{start, Command, Event, Input, Output};
use norisk_voice::view::{VoicePhase, VoiceView};
use serde_json::json;
use tokio::sync::mpsc::UnboundedSender;

const ME: &str = "00000000-0000-4000-8000-000000000001";
const FRIEND: &str = "00000000-0000-4000-8000-000000000002";

struct Game {
    inputs: UnboundedSender<Input>,
    outputs: Receiver<Output>,
}

impl Game {
    fn new() -> Self {
        let (sender, outputs) = channel();
        let inputs = start(move |output| sender.send(output).unwrap()).unwrap();
        let game = Self { inputs, outputs };
        game.command(json!({ "type": "account", "uuid": ME, "name": "Steve" }));
        game.until_state(|view| view.me.to_string() == ME);
        game
    }

    fn command(&self, command: serde_json::Value) {
        assert!(self.inputs.send(Input::Command(serde_json::from_value::<Command>(command).unwrap())).is_ok());
    }

    fn until_state(&self, wanted: impl Fn(&VoiceView) -> bool) -> Vec<String> {
        let mut channels = Vec::new();
        loop {
            match self.outputs.recv_timeout(Duration::from_secs(2)).expect("state arrives") {
                Output::Frame(body) => channels.push(String::from_utf8_lossy(&body[1..=usize::from(body[0])]).into_owned()),
                Output::Event(Event::State { view }) if wanted(&view) => return channels,
                Output::Event(_) => {}
            }
        }
    }
}

#[test]
fn calling_a_friend_dials_and_hanging_up_leaves() {
    let game = Game::new();
    game.command(json!({ "type": "call", "players": [FRIEND] }));
    let sent = game.until_state(|view| view.phase == VoicePhase::Dialing);
    assert_eq!(sent, ["nrc:join", "voicechat:request_secret", "nrc:call", "nrc:voice_status"]);
    game.command(json!({ "type": "hangUp" }));
    assert_eq!(game.until_state(|view| view.phase == VoicePhase::Idle), ["nrc:leave"]);
}

#[test]
fn muting_outside_a_call_is_remembered() {
    let game = Game::new();
    game.command(json!({ "type": "muted", "muted": true }));
    assert!(game.until_state(|view| view.muted).is_empty());
}

#[test]
fn the_game_can_ask_for_the_audio_devices() {
    let game = Game::new();
    game.command(json!({ "type": "listDevices" }));
    let is_list = |output: Output| matches!(output, Output::Event(Event::Devices { .. }));
    assert!(is_list(game.outputs.recv_timeout(Duration::from_secs(10)).unwrap()));
}
