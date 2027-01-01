use noriskclient_launcher_v3_lib::integrations::modrinth::*;

#[test]
fn reads_ids_from_a_cdn_link() {
    let url = "https://cdn.modrinth.com/data/4XJZeZbM/versions/kD7KNe4P/letsdo-API-fabric-1.2.15-fabric.jar";
    assert_eq!(
        ids_from_cdn_url(url),
        Some(("4XJZeZbM".to_string(), "kD7KNe4P".to_string()))
    );
}

#[test]
fn rejects_links_from_elsewhere() {
    assert_eq!(
        ids_from_cdn_url("https://example.com/data/a/versions/b/c.jar"),
        None
    );
    assert_eq!(
        ids_from_cdn_url("https://cdn.modrinth.com/other/a/versions/b/c.jar"),
        None
    );
    assert_eq!(
        ids_from_cdn_url("https://cdn.modrinth.com/data/a/files/b/c.jar"),
        None
    );
}

#[test]
fn rejects_a_truncated_link() {
    assert_eq!(
        ids_from_cdn_url("https://cdn.modrinth.com/data/4XJZeZbM"),
        None
    );
    assert_eq!(
        ids_from_cdn_url("https://cdn.modrinth.com/data/4XJZeZbM/versions"),
        None
    );
    assert_eq!(ids_from_cdn_url(""), None);
}

#[test]
fn accepts_the_hosts_modrinth_allows() {
    assert!(is_whitelisted_modpack_url(
        "https://cdn.modrinth.com/data/a/versions/b/c.jar"
    ));
    assert!(is_whitelisted_modpack_url(
        "https://github.com/o/r/releases/x.jar"
    ));
    assert!(is_whitelisted_modpack_url(
        "https://raw.githubusercontent.com/o/r/main/x.jar"
    ));
    assert!(is_whitelisted_modpack_url(
        "https://gitlab.com/o/r/-/raw/main/x.jar"
    ));
}

#[test]
fn rejects_other_hosts_and_plain_http() {
    assert!(!is_whitelisted_modpack_url("https://example.com/x.jar"));
    assert!(!is_whitelisted_modpack_url(
        "https://evil.cdn.modrinth.com.attacker.net/x.jar"
    ));
    assert!(!is_whitelisted_modpack_url(
        "http://cdn.modrinth.com/data/a/versions/b/c.jar"
    ));
    assert!(!is_whitelisted_modpack_url(""));
}

fn primary_file(files: &[(&str, bool)]) -> Option<String> {
    let files: Vec<serde_json::Value> = files
        .iter()
        .map(|(filename, primary)| {
            serde_json::json!({
                "hashes": {}, "url": "", "filename": filename, "primary": primary, "size": 1
            })
        })
        .collect();
    let version: ModrinthVersion = serde_json::from_value(serde_json::json!({
        "id": "v", "project_id": "p", "featured": false, "name": "n", "version_number": "1",
        "game_versions": [], "version_type": "release", "loaders": [], "files": files,
        "date_published": ""
    }))
    .unwrap();
    version
        .files
        .into_iter()
        .find(|file| file.primary)
        .map(|file| file.filename)
}

#[test]
fn the_mod_is_picked_over_its_source_code() {
    let picked = Some("mod-1.0.jar".to_string());
    assert_eq!(
        primary_file(&[("mod-1.0-sources.jar", true), ("mod-1.0.jar", false)]),
        picked
    );
    assert_eq!(
        primary_file(&[("mod-1.0-sources.jar", false), ("mod-1.0.jar", false)]),
        picked
    );
    assert_eq!(
        primary_file(&[
            ("mod-1.0-sources.jar", true),
            ("mod-1.0-javadoc.jar", false),
            ("mod-1.0.jar", false)
        ]),
        picked
    );
}

#[test]
fn other_files_keep_the_choice_of_the_author() {
    assert_eq!(
        primary_file(&[("mod-api.jar", false), ("mod-1.0.jar", true)]),
        Some("mod-1.0.jar".to_string())
    );
    assert_eq!(
        primary_file(&[("mod-1.0-sources.jar", true), ("readme.txt", false)]),
        Some("mod-1.0-sources.jar".to_string())
    );
}

#[test]
fn reads_what_the_author_disclosed_about_ai() {
    let response: ModrinthDisclosuresResponse = serde_json::from_str(
        r#"{"disclosures":[
            {"type":"ai_content","note":"The parser was generated.","uses":["code","text"],"updated_at":"2026-12-23T22:38:02Z"},
            {"type":"epilepsy_triggers","note":null,"updated_at":"2026-12-23T22:38:02Z"}
        ]}"#,
    )
    .unwrap();

    assert_eq!(response.disclosures.len(), 2);
    assert_eq!(response.disclosures[0].disclosure_type, "ai_content");
    assert_eq!(response.disclosures[0].uses, ["code", "text"]);
    assert_eq!(
        response.disclosures[0].note.as_deref(),
        Some("The parser was generated.")
    );
    assert!(response.disclosures[1].uses.is_empty());
}
