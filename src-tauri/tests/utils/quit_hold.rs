use noriskclient_launcher_v3_lib::utils::quit_hold::QuitHold;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

fn hold() -> (&'static QuitHold, Arc<AtomicUsize>, impl Fn() -> bool) {
    let hold: &'static QuitHold = Box::leak(Box::new(QuitHold::new()));
    let quits = Arc::new(AtomicUsize::new(0));
    let counter = quits.clone();
    let quit = move || {
        let counter = counter.clone();
        hold.quit_after_games(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        })
    };
    (hold, quits, quit)
}

#[test]
fn without_a_game_nothing_holds_the_quit_back() {
    let (hold, _, quit) = hold();
    assert!(!quit());
    drop(hold.game_started());
    assert!(!quit());
    assert!(!hold.is_quitting());
}

#[test]
fn the_launcher_quits_once_after_the_last_game() {
    let (hold, quits, quit) = hold();
    let (first, second) = (hold.game_started(), hold.game_started());
    assert!(quit() && quit());
    drop(first);
    assert!(hold.is_quitting());
    assert_eq!(quits.load(Ordering::SeqCst), 0);
    drop(second);
    assert_eq!(quits.load(Ordering::SeqCst), 1);
}

#[test]
fn opening_the_launcher_again_keeps_it_open_after_the_game() {
    let (hold, quits, quit) = hold();
    let game = hold.game_started();
    assert!(quit());
    hold.stay_open();
    drop(game);
    assert_eq!(quits.load(Ordering::SeqCst), 0);
}
