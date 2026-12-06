use noriskclient_launcher_v3_lib::state::ads_choice_store::*;

fn record(choice: AdsChoice, decided_at: i64, declines: i64, next_ask_at: Option<i64>, reminder_views: i64) -> AdsChoiceRecord {
    AdsChoiceRecord { choice, decided_at, declines, next_ask_at, reminder_views, last_view_at: None }
}

#[tokio::test]
async fn a_fresh_launcher_has_no_ads_decision() {
    let pool = crate::harness::test_pool().await;
    assert_eq!(load(&pool).await.unwrap(), None);
}

#[tokio::test]
async fn a_saved_decision_with_its_reminder_is_read_back() {
    let pool = crate::harness::test_pool().await;
    let declined = AdsChoiceRecord {
        last_view_at: Some(1_700_100_500_000),
        ..record(AdsChoice::Off, 1_700_000_000_000, 2, Some(1_700_100_000_000), 1)
    };
    save(&pool, &declined).await.unwrap();
    assert_eq!(load(&pool).await.unwrap(), Some(declined));
}

#[tokio::test]
async fn a_new_decision_replaces_the_old_one() {
    let pool = crate::harness::test_pool().await;
    save(&pool, &record(AdsChoice::Off, 1, 3, Some(9), 2)).await.unwrap();
    let accepted = record(AdsChoice::On, 2, 0, None, 0);
    save(&pool, &accepted).await.unwrap();
    assert_eq!(load(&pool).await.unwrap(), Some(accepted));
}

#[tokio::test]
async fn a_cleared_decision_is_gone() {
    let pool = crate::harness::test_pool().await;
    save(&pool, &record(AdsChoice::Off, 1, 1, Some(2), 0)).await.unwrap();
    clear(&pool).await.unwrap();
    assert_eq!(load(&pool).await.unwrap(), None);
}
