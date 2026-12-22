use noriskclient_launcher_v3_lib::commands::content_command::InstallContentPayload;
use noriskclient_launcher_v3_lib::integrations::unified_mod::ModPlatform;
use noriskclient_launcher_v3_lib::utils::profile_utils::ContentType;
use uuid::Uuid;

fn target_for(content_type: ContentType, file_name: &str, loaders: &[&str]) -> ContentType {
    InstallContentPayload {
        profile_id: Uuid::nil(),
        project_id: "8oi3bsk5".into(),
        version_id: "urbokcOc".into(),
        file_name: file_name.into(),
        download_url: String::new(),
        file_hash_sha1: None,
        file_fingerprint: None,
        content_name: None,
        version_number: None,
        content_type,
        loaders: Some(loaders.iter().map(|loader| loader.to_string()).collect()),
        game_versions: None,
        source: ModPlatform::Modrinth,
    }
    .target_content_type()
}

#[test]
fn only_datapack_zips_leave_the_mods_folder() {
    assert_eq!(target_for(ContentType::Mod, "Terralith.zip", &["datapack"]), ContentType::DataPack);
    assert_eq!(target_for(ContentType::Mod, "Terralith.jar", &["fabric", "datapack"]), ContentType::Mod);
    assert_eq!(target_for(ContentType::Mod, "Terralith.jar", &["fabric"]), ContentType::Mod);
    assert_eq!(target_for(ContentType::ResourcePack, "Pack.zip", &["minecraft"]), ContentType::ResourcePack);
}
