use noriskclient_launcher_v3_lib::state::active_skin_state::ActiveSkinManager;

#[tokio::test]
async fn a_file_with_invalid_utf8_still_gives_back_the_skins_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("active_skins.json");
    let uuid = "069a79f444e94726a5befca90e38aaf5";
    let saved = serde_json::json!({
        "skins": { uuid: { "uuid": uuid, "base64_data": "c2tpbg==", "variant": "slim", "source": "caf?" } }
    });
    let bytes: Vec<u8> = saved
        .to_string()
        .bytes()
        .map(|byte| if byte == b'?' { 0xE9 } else { byte })
        .collect();
    std::fs::write(&path, bytes).unwrap();

    let skin = ActiveSkinManager::new(path).unwrap().get(uuid).await;

    assert_eq!(skin.expect("the saved skin must be loaded").base64_data, "c2tpbg==");
}
