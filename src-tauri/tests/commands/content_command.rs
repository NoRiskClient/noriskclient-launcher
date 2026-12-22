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
fn a_datapack_zip_goes_to_datapacks_even_when_sent_as_a_mod() {
    assert_eq!(target_for(ContentType::Mod, "Terralith.zip", &["datapack"]), ContentType::DataPack);
    assert_eq!(target_for(ContentType::DataPack, "Terralith.zip", &["datapack", "fabric"]), ContentType::DataPack);
}

#[test]
fn a_mod_jar_goes_to_mods_even_when_sent_as_a_datapack() {
    assert_eq!(target_for(ContentType::DataPack, "Terralith.jar", &["fabric"]), ContentType::Mod);
    assert_eq!(target_for(ContentType::Mod, "Terralith.jar", &["fabric", "datapack"]), ContentType::Mod);
}

#[test]
fn files_without_a_matching_loader_keep_the_requested_type() {
    assert_eq!(target_for(ContentType::DataPack, "Pack.zip", &[]), ContentType::DataPack);
    assert_eq!(target_for(ContentType::ResourcePack, "Pack.zip", &["minecraft"]), ContentType::ResourcePack);
}
