use noriskclient_launcher_v3_lib::minecraft::launch::game_start::GameStart;
use std::time::Instant;

fn game_start() -> GameStart {
    GameStart::new(1, Instant::now())
}

#[test]
fn names_each_stage_once_until_the_sound_is_ready() {
    let mut start = game_start();
    assert_eq!(start.read(b"Loading 189 mods:\n"), ["first output"]);
    assert_eq!(start.read(b"SpongePowered MIXIN Subsystem Version=0.8.7\n"), ["mod loader is up"]);
    assert!(start.read(b"SpongePowered MIXIN Subsystem Version=0.8.7\n").is_empty());
    assert_eq!(start.read(b"Backend library: LWJGL version 3.3.3\n"), ["opening its window"]);
    assert!(!start.is_done());
    assert_eq!(start.read(b"Sound engine started\n"), ["sound is ready"]);
    assert!(start.is_done());
}

#[test]
fn finds_a_stage_that_is_split_between_two_reads() {
    let mut start = game_start();
    start.read(b"[Render thread/INFO]: Backend lib");
    assert_eq!(start.read(b"rary: LWJGL version 3.3.3\n"), ["opening its window"]);
}

#[test]
fn a_game_without_mod_loader_is_done_as_well() {
    let mut start = game_start();
    start.read(b"Setting user: Player\nBackend library: LWJGL version 3.3.3\nSound engine started\n");
    assert!(start.is_done());
}
