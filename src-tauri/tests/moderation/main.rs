use noriskclient_launcher_v3_lib::minecraft::dto::report::{
    chat_message_report, player_report, BlockList, PlayerReportReason, ReportReason,
};
use uuid::Uuid;

fn accused() -> Uuid {
    Uuid::parse_str("26a4fcde-de39-4ff0-8ea1-786582b7d8ee").unwrap()
}

#[test]
fn a_chat_report_names_the_message_the_sender_and_the_reasons() {
    let body = chat_message_report(
        accused(),
        "m-42",
        &[ReportReason::HateSpeech, ReportReason::SpamOrFraud],
        " insults me ",
    )
    .unwrap();
    assert_eq!(
        body["type"],
        "gg.norisk.networking.model.moderation.reports.data.ChatMessageReport"
    );
    assert_eq!(body["accusedId"], "26a4fcde-de39-4ff0-8ea1-786582b7d8ee");
    assert_eq!(body["messageId"], "m-42");
    assert_eq!(
        body["additionalInfo"],
        "Reasons: Hate speech, Spam or fraud\nNote: insults me"
    );
}

#[test]
fn a_player_report_sends_one_reason_and_the_note() {
    let body = player_report(accused(), PlayerReportReason::InappropriateSkin, " offensive ").unwrap();
    assert_eq!(
        body["type"],
        "gg.norisk.networking.model.moderation.reports.data.PlayerReport"
    );
    assert_eq!(body["accusedId"], "26a4fcde-de39-4ff0-8ea1-786582b7d8ee");
    assert_eq!(body["reason"], "INAPPROPRIATE_SKIN");
    assert_eq!(body["additionalInfo"], "offensive");
}

#[test]
fn a_player_report_without_a_note_leaves_it_out() {
    let body = player_report(accused(), PlayerReportReason::Other, "  ").unwrap();
    assert!(body.get("additionalInfo").is_none());
}

#[test]
fn a_player_report_note_is_limited_to_1000_characters() {
    assert!(player_report(accused(), PlayerReportReason::Other, &"x".repeat(1000)).is_ok());
    assert!(player_report(accused(), PlayerReportReason::Other, &"x".repeat(1001)).is_err());
}

#[test]
fn every_player_reason_can_be_chosen_from_the_app() {
    let reasons: Vec<PlayerReportReason> = serde_json::from_str(
        r#"["INAPPROPRIATE_NAME","INAPPROPRIATE_SKIN","INAPPROPRIATE_COSMETIC","HATE_SPEECH","HARASSMENT","CHEATING","SPAM_OR_FRAUD","OTHER"]"#,
    )
    .unwrap();
    assert_eq!(reasons.len(), 8);
}

#[test]
fn a_chat_report_needs_a_reason_and_a_short_note() {
    assert!(chat_message_report(accused(), "m", &[], "").is_err());
    assert!(chat_message_report(accused(), "m", &[ReportReason::Other], &"x".repeat(201)).is_err());
}

#[test]
fn a_chat_report_needs_a_message() {
    assert!(chat_message_report(accused(), " ", &[ReportReason::Other], "").is_err());
}

#[test]
fn the_block_list_keeps_each_player_and_tolerates_a_missing_name() {
    let list: BlockList = serde_json::from_str(
        r#"{"blocked":[{"userId":"26a4fcde-de39-4ff0-8ea1-786582b7d8ee","name":"Griefer"},{"userId":"069a79f4-44e9-4726-a5be-fca90e38aaf5","name":null}]}"#,
    )
    .unwrap();
    assert_eq!(list.blocked.len(), 2);
    assert_eq!(list.blocked[0].user_id, accused());
    assert_eq!(list.blocked[0].name.as_deref(), Some("Griefer"));
    assert_eq!(list.blocked[1].name, None);
}
