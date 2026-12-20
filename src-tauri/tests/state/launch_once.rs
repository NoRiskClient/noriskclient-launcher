use dashmap::DashMap;
use noriskclient_launcher_v3_lib::state::process_state::spawn_once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use uuid::Uuid;

#[tokio::test]
async fn a_double_click_starts_the_profile_once_and_a_later_click_starts_it_again() {
    let launches = DashMap::new();
    let started = Arc::new(AtomicU32::new(0));
    let finish = Arc::new(tokio::sync::Notify::new());
    let profile = Uuid::new_v4();
    let launch = || {
        let (started, finish) = (started.clone(), finish.clone());
        async move {
            started.fetch_add(1, Ordering::SeqCst);
            finish.notified().await;
        }
    };

    spawn_once(&launches, profile, launch());
    spawn_once(&launches, profile, launch());
    tokio::task::yield_now().await;
    assert_eq!(started.load(Ordering::SeqCst), 1);

    finish.notify_one();
    while !launches.get(&profile).unwrap().is_finished() {
        tokio::task::yield_now().await;
    }
    spawn_once(&launches, profile, launch());
    tokio::task::yield_now().await;
    assert_eq!(started.load(Ordering::SeqCst), 2);
}
