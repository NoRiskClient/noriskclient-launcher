use noriskclient_launcher_v3_lib::minecraft::launch::unpack_turn::{hold_until_unpacked, UnpackTurn, UnpackTurns};
use std::future::ready;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;
use tokio::time::timeout;

const STILL_WAITING: Duration = Duration::from_millis(600);
const SOON: Duration = Duration::from_secs(5);
const LONG: Duration = Duration::from_secs(60);

fn next_start(turns: &Arc<UnpackTurns>, folder: &Path) -> JoinHandle<UnpackTurn> {
    let (turns, folder) = (turns.clone(), folder.to_path_buf());
    tokio::spawn(async move { turns.wait(&folder, ready(())).await })
}

async fn is_waiting(start: &mut JoinHandle<UnpackTurn>) -> bool {
    timeout(STILL_WAITING, start).await.is_err()
}

async fn continues(start: JoinHandle<UnpackTurn>) {
    timeout(SOON, start).await.expect("the next start has to continue").unwrap();
}

async fn next_start_waits_for(before: &str, last: &str) {
    let folder = tempfile::tempdir().unwrap();
    let game_log = folder.path().join("game.log");
    let turns = Arc::new(UnpackTurns::default());
    let turn = turns.wait(folder.path(), ready(())).await;
    tokio::spawn(hold_until_unpacked(turn, game_log.clone(), LONG));
    let mut next = next_start(&turns, folder.path());

    std::fs::write(&game_log, before).unwrap();
    assert!(is_waiting(&mut next).await);

    std::fs::write(&game_log, format!("{before}{last}")).unwrap();
    continues(next).await;
}

#[tokio::test]
async fn second_start_in_a_folder_waits_until_fabric_has_unpacked_the_mods() {
    next_start_waits_for(
        "[12:00:00] [main/INFO]: Loading Minecraft 1.21.11 with Fabric Loader 0.20.1\n[12:00:01] [main/INFO]: Loading 189 mods:\n",
        "[12:00:02] [main/INFO]: SpongePowered MIXIN Subsystem Version=0.8.7\n",
    )
    .await;
}

#[tokio::test]
async fn second_start_continues_when_the_first_one_stops_with_an_error_window() {
    next_start_waits_for("[main/INFO]: Loading 189 mods:\n", "[main/ERROR]: Incompatible mods found!\n").await;
    next_start_waits_for("Loading Minecraft\n", "[12:00:00] [ERROR] [FabricLoader/]: Uncaught exception\n").await;
}

#[tokio::test]
async fn second_start_continues_when_the_game_never_reports_anything() {
    let folder = tempfile::tempdir().unwrap();
    let turns = Arc::new(UnpackTurns::default());
    let turn = turns.wait(folder.path(), ready(())).await;
    let next = next_start(&turns, folder.path());

    hold_until_unpacked(turn, folder.path().join("missing.log"), Duration::from_millis(1)).await;
    continues(next).await;
}

#[tokio::test]
async fn second_start_continues_when_the_first_game_closes_while_unpacking() {
    let folder = tempfile::tempdir().unwrap();
    let turns = Arc::new(UnpackTurns::default());
    let turn = turns.wait(folder.path(), ready(())).await;
    let unpacking = tokio::spawn(hold_until_unpacked(turn, folder.path().join("game.log"), LONG));
    let mut next = next_start(&turns, folder.path());
    assert!(is_waiting(&mut next).await);

    unpacking.abort();
    continues(next).await;
}

#[tokio::test]
async fn cancelled_waiting_start_does_not_block_the_one_after_it() {
    let folder = tempfile::tempdir().unwrap();
    let turns = Arc::new(UnpackTurns::default());
    let turn = turns.wait(folder.path(), ready(())).await;
    let mut cancelled = next_start(&turns, folder.path());
    assert!(is_waiting(&mut cancelled).await);
    cancelled.abort();

    let next = next_start(&turns, folder.path());
    drop(turn);
    continues(next).await;
}

#[tokio::test]
async fn only_the_same_folder_waits() {
    let root = tempfile::tempdir().unwrap();
    let (shared, other) = (root.path().join("shared"), root.path().join("other"));
    std::fs::create_dir(&shared).unwrap();
    std::fs::create_dir(&other).unwrap();
    let turns = Arc::new(UnpackTurns::default());
    let _turn = turns.wait(&shared, ready(())).await;

    continues(next_start(&turns, &other)).await;
    assert!(is_waiting(&mut next_start(&turns, &other.join("..").join("shared"))).await);
}

#[tokio::test]
async fn only_a_start_that_has_to_wait_says_so() {
    let folder = tempfile::tempdir().unwrap();
    let turns = Arc::new(UnpackTurns::default());
    let said_so = AtomicBool::new(false);
    let say_so = || async { said_so.store(true, Ordering::SeqCst) };

    let turn = turns.wait(folder.path(), say_so()).await;
    assert!(!said_so.load(Ordering::SeqCst));

    assert!(timeout(STILL_WAITING, turns.wait(folder.path(), say_so())).await.is_err());
    assert!(said_so.load(Ordering::SeqCst));
    drop(turn);
}
