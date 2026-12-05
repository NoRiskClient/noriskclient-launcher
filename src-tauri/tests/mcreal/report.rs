use noriskclient_launcher_v3_lib::minecraft::dto::report::ReportReason;
use noriskclient_launcher_v3_lib::minecraft::dto::mcreal::{
    McRealId, McRealReport,
};
use uuid::Uuid;

fn accused() -> Uuid {
    Uuid::parse_str("26a4fcde-de39-4ff0-8ea1-786582b7d8ee").unwrap()
}

fn post() -> McRealId {
    McRealId::parse("65f1c2a3b4c5d6e7f8a9b0c1").unwrap()
}

#[test]
fn a_post_report_names_the_post_the_player_and_the_reasons() {
    let body = McRealReport::new(
        accused(),
        post(),
        None,
        &[
            ReportReason::SpamOrFraud,
            ReportReason::HateSpeech,
        ],
        "",
    )
    .unwrap()
    .body();
    assert_eq!(
        body["type"],
        "gg.norisk.networking.model.moderation.reports.data.McRealPostReport"
    );
    assert_eq!(body["accusedId"], "26a4fcde-de39-4ff0-8ea1-786582b7d8ee");
    assert_eq!(body["postId"], "65f1c2a3b4c5d6e7f8a9b0c1");
    assert_eq!(
        body["additionalInfo"],
        "Reasons: Spam or fraud, Hate speech"
    );
    assert!(body.get("commentId").is_none());
}

#[test]
fn a_comment_report_also_names_the_comment() {
    let comment = McRealId::parse("65f1c2a3b4c5d6e7f8a9b0d1").unwrap();
    let body = McRealReport::new(
        accused(),
        post(),
        Some(comment),
        &[ReportReason::Other],
        "rude",
    )
    .unwrap()
    .body();
    assert_eq!(
        body["type"],
        "gg.norisk.networking.model.moderation.reports.data.McRealCommentReport"
    );
    assert_eq!(body["commentId"], "65f1c2a3b4c5d6e7f8a9b0d1");
    assert_eq!(body["additionalInfo"], "Reasons: Other\nNote: rude");
}

#[test]
fn a_report_needs_at_least_one_reason() {
    assert!(McRealReport::new(accused(), post(), None, &[], "spam").is_err());
}

#[test]
fn a_report_note_is_limited_to_200_characters() {
    assert!(McRealReport::new(
        accused(),
        post(),
        None,
        &[ReportReason::Other],
        &"x".repeat(200)
    )
    .is_ok());
    assert!(McRealReport::new(
        accused(),
        post(),
        None,
        &[ReportReason::Other],
        &"x".repeat(201)
    )
    .is_err());
}

#[test]
fn every_reason_can_be_chosen_from_the_app() {
    let reasons: Vec<ReportReason> =
        serde_json::from_str(r#"["OBSCENITY","HATE_SPEECH","COPYRIGHT_INFRINGEMENT","PRIVACY_VIOLATION","SPAM_OR_FRAUD","INAPPROPRIATE_FOR_MINORS","OTHER"]"#)
            .unwrap();
    assert_eq!(reasons.len(), 7);
}
