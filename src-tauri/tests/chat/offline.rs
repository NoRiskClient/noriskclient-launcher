use super::presence::friend;
use noriskclient_launcher_v3_lib::friends::models::{FriendsFriendUser, OnlineState};
use noriskclient_launcher_v3_lib::state::db;
use noriskclient_launcher_v3_lib::state::offline_snapshot::{forget_account, OfflineSnapshot, Part};
use uuid::Uuid;

#[tokio::test]
async fn friends_are_readable_without_the_server_but_nobody_looks_online() {
    let pool = db::open_in_memory().await.unwrap();
    let mine = OfflineSnapshot { pool: &pool, account: Uuid::from_u128(1), is_experimental: false };
    let mut dev = friend(2);
    dev.state = OnlineState::Busy;
    dev.clients = vec!["launcher".into()];
    dev.server = Some("example.net".into());
    mine.save(Part::Friends, &vec![dev.as_offline()]).await.unwrap();

    let stored: Vec<FriendsFriendUser> = mine.load(Part::Friends).await.unwrap();
    assert_eq!((stored[0].username.as_str(), stored[0].state), ("Dev", OnlineState::Offline));
    assert!(stored[0].clients.is_empty() && stored[0].server.is_none());
}

#[tokio::test]
async fn the_newest_copy_belongs_to_one_account_and_server_and_goes_with_the_account() {
    let pool = db::open_in_memory().await.unwrap();
    let owner = |account: u128, is_experimental| OfflineSnapshot { pool: &pool, account: Uuid::from_u128(account), is_experimental };
    for value in ["old", "new"] {
        owner(1, false).save(Part::Chats, &value).await.unwrap();
    }
    owner(2, false).save(Part::Chats, &"other").await.unwrap();
    assert_eq!(owner(1, false).load::<String>(Part::Chats).await.as_deref(), Some("new"));
    assert_eq!(owner(1, true).load::<String>(Part::Chats).await, None);

    forget_account(&pool, &Uuid::from_u128(1)).await.unwrap();
    assert_eq!(owner(1, false).load::<String>(Part::Chats).await, None);
    assert_eq!(owner(2, false).load::<String>(Part::Chats).await.as_deref(), Some("other"));
}

#[tokio::test]
async fn a_copy_of_another_shape_counts_as_missing() {
    let pool = db::open_in_memory().await.unwrap();
    let mine = OfflineSnapshot { pool: &pool, account: Uuid::from_u128(1), is_experimental: false };
    mine.save(Part::Friends, &"nonsense").await.unwrap();
    assert!(mine.load::<Vec<FriendsFriendUser>>(Part::Friends).await.is_none());
}
