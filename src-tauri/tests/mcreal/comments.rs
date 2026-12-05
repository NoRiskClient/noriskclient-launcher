use noriskclient_launcher_v3_lib::minecraft::dto::mcreal::{
    McRealComment, McRealCommentPage, McRealCommentText,
};

const AUTHOR: &str = "26a4fcde-de39-4ff0-8ea1-786582b7d8ee";
const RATER: &str = "0f3c1a2b-9d8e-4f7a-b6c5-d4e3f2a1b0c9";

fn comment_json(id: &str, parent: Option<&str>, my_rating: Option<bool>) -> serde_json::Value {
    serde_json::json!({
        "comment": {
            "_id": id, "postId": "65f1c2a3b4c5d6e7f8a9b0c1", "author": AUTHOR, "text": "nice shot",
            "time": "18:31:07.123", "parentCommentId": parent,
            "ratings": [{"user": RATER, "isPositive": false}], "comments": []
        },
        "replies": 2, "likes": 3, "dislikes": 1,
        "userRating": my_rating.map(|positive| serde_json::json!({"user": AUTHOR, "isPositive": positive}))
    })
}

#[test]
fn a_comment_page_counts_the_threads_and_all_comments_separately() {
    let page = serde_json::json!({
        "singleTotalComments": 2, "totalComments": 5,
        "comments": [comment_json("65f1c2a3b4c5d6e7f8a9b0d1", None, None), comment_json("65f1c2a3b4c5d6e7f8a9b0d2", None, None)]
    });
    let page = McRealCommentPage::from_json(&page.to_string()).unwrap();
    assert_eq!(page.threads_total, 2);
    assert_eq!(page.all_total, 5);
    assert_eq!(page.comments.len(), 2);
}

#[test]
fn a_comment_does_not_reveal_who_rated_it() {
    let comment =
        McRealComment::from_json(&comment_json("65f1c2a3b4c5d6e7f8a9b0d1", None, None).to_string())
            .unwrap();
    assert!(!serde_json::to_string(&comment).unwrap().contains(RATER));
    assert_eq!(
        (comment.likes, comment.dislikes, comment.replies),
        (3, 1, 2)
    );
}

#[test]
fn a_comment_knows_my_vote() {
    let liked = McRealComment::from_json(
        &comment_json("65f1c2a3b4c5d6e7f8a9b0d1", None, Some(true)).to_string(),
    )
    .unwrap();
    let untouched =
        McRealComment::from_json(&comment_json("65f1c2a3b4c5d6e7f8a9b0d1", None, None).to_string())
            .unwrap();
    assert_eq!(liked.my_vote, Some(true));
    assert_eq!(untouched.my_vote, None);
}

#[test]
fn a_reply_names_the_comment_it_answers() {
    let reply = McRealComment::from_json(
        &comment_json(
            "65f1c2a3b4c5d6e7f8a9b0d2",
            Some("65f1c2a3b4c5d6e7f8a9b0d1"),
            None,
        )
        .to_string(),
    )
    .unwrap();
    assert_eq!(reply.parent_id.as_deref(), Some("65f1c2a3b4c5d6e7f8a9b0d1"));
}

#[test]
fn a_comment_shows_its_time_without_fractions_of_a_second() {
    let comment =
        McRealComment::from_json(&comment_json("65f1c2a3b4c5d6e7f8a9b0d1", None, None).to_string())
            .unwrap();
    assert_eq!(comment.time, "18:31");
}

#[test]
fn a_comment_needs_some_text() {
    assert!(McRealCommentText::parse("").is_err());
    assert!(McRealCommentText::parse("   \n ").is_err());
}

#[test]
fn a_comment_is_trimmed_before_it_is_sent() {
    assert_eq!(McRealCommentText::parse("  gg  ").unwrap().as_str(), "gg");
}

#[test]
fn a_comment_may_have_up_to_150_characters_including_emoji() {
    assert!(McRealCommentText::parse(&"ä".repeat(150)).is_ok());
    assert!(McRealCommentText::parse(&"🔥".repeat(150)).is_ok());
    assert!(McRealCommentText::parse(&"a".repeat(151)).is_err());
}
