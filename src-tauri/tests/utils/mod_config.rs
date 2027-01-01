use std::fs;
use std::io::Write;

use noriskclient_launcher_v3_lib::state::profile_state::ModLoader;
use noriskclient_launcher_v3_lib::utils::mod_config::{
    belongs_to_mod, declared_mod_ids, list_config_files, read_config_file, read_mod_ids, read_mod_links, write_config_file,
};

fn ids(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

#[test]
fn ids_of_every_loader_are_read() {
    assert_eq!(declared_mod_ids("fabric.mod.json", r#"{"id":"sodium"}"#), ids(&["sodium"]));
    assert_eq!(declared_mod_ids("quilt.mod.json", r#"{"quilt_loader":{"id":"ok_zoomer"}}"#), ids(&["ok_zoomer"]));
    let toml = "[[mods]]\nmodId=\"create\" # main\n[[dependencies.create]]\nmodId=\"minecraft\"\n[[mods]]\nmodId='ponder'\n";
    assert_eq!(declared_mod_ids("META-INF/mods.toml", toml), ids(&["create", "ponder"]));
    assert!(declared_mod_ids("fabric.mod.json", "not json").is_empty());
}

#[test]
fn files_are_matched_by_mod_id() {
    assert!(belongs_to_mod("sodium-options", "sodium"));
    assert!(belongs_to_mod("Create-Client", "create"));
    assert!(belongs_to_mod("cloth-config", "cloth-config"));
    assert!(belongs_to_mod("sodium-extra-options", "sodium-extra"));
    assert!(!belongs_to_mod("sodium-extra-options", "sodium"));
    assert!(!belongs_to_mod("options", "sodium"));
    assert!(!belongs_to_mod("anything", "--"));
}

#[test]
fn ids_are_read_from_a_jar() {
    let dir = tempfile::tempdir().unwrap();
    let jar = dir.path().join("mod.jar.disabled");
    let mut zip = zip::ZipWriter::new(fs::File::create(&jar).unwrap());
    zip.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(br#"{"id":"sodium"}"#).unwrap();
    zip.finish().unwrap();
    assert_eq!(read_mod_ids(&jar).unwrap(), ids(&["sodium"]));
    assert!(read_mod_ids(&dir.path().join("not-downloaded.jar")).unwrap().is_empty());
}

fn jar_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn links_of_a_fabric_jar_cover_the_jars_inside() {
    let dir = tempfile::tempdir().unwrap();
    let jar = dir.path().join("mod.jar");
    let inner = jar_bytes(&[("fabric.mod.json", br#"{"id":"inner","version":"1","depends":{"ignored":"*"}}"#)]);
    let manifest = br#"{"id":"outer","version":"1","provides":["alias"],"depends":{"sodium":">=1"},"recommends":{"iris":"*"}}"#;
    fs::write(&jar, jar_bytes(&[("fabric.mod.json", manifest), ("META-INF/jars/inner.jar", &inner)])).unwrap();

    let links = read_mod_links(&jar, ModLoader::Fabric).unwrap();

    assert_eq!(links.provides, ids(&["outer", "alias", "inner"]));
    assert_eq!(links.requires, ids(&["sodium"]));
}

#[test]
fn links_of_a_forge_jar_hold_only_what_the_client_must_have() {
    let dir = tempfile::tempdir().unwrap();
    let jar = dir.path().join("mod.jar");
    let toml = br#"
[[mods]]
modId="addon"
[[dependencies.addon]]
    modId="create" # main
    mandatory=true
[[dependencies.addon]]
    modId="jei"
    mandatory=false
[[dependencies.addon]]
    modId="curios"
    type="optional"
[[dependencies.addon]]
    modId="geckolib"
    type="required"
[[dependencies.addon]]
    modId="serveronly"
    side="SERVER"
"#;
    let other_loader = br#"{"id":"addon","version":"1","depends":{"fabric-api":"*"}}"#;
    fs::write(&jar, jar_bytes(&[("META-INF/mods.toml", toml), ("fabric.mod.json", other_loader)])).unwrap();

    for loader in [ModLoader::Forge, ModLoader::NeoForge] {
        let links = read_mod_links(&jar, loader).unwrap();
        assert_eq!(links.provides, ids(&["addon"]));
        assert_eq!(links.requires, ids(&["create", "geckolib"]));
    }
}

#[test]
fn only_settings_files_of_the_mod_are_listed() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    assert!(list_config_files(&config, &ids(&["sodium"])).unwrap().is_empty());
    fs::create_dir_all(config.join("sodium/presets")).unwrap();
    for file in ["sodium-options.json", "iris.properties", "sodium/presets/low.toml", "sodium/cache.bin"] {
        fs::write(config.join(file), "x").unwrap();
    }
    assert_eq!(
        list_config_files(&config, &ids(&["sodium"])).unwrap(),
        ids(&["sodium-options.json", "sodium/presets/low.toml"])
    );
}

#[test]
fn saving_keeps_line_endings_and_refuses_a_file_that_changed() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.toml");
    fs::write(&file, "a=1\r\nb=2\r\n").unwrap();
    let text = read_config_file(dir.path(), "a.toml").unwrap();
    assert_eq!(text, "a=1\nb=2\n");
    write_config_file(dir.path(), "a.toml", &text, "a=5\nb=2\n").unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "a=5\r\nb=2\r\n");
    assert!(write_config_file(dir.path(), "a.toml", &text, "a=9\n").is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "a=5\r\nb=2\r\n");
}

#[test]
fn files_outside_the_config_folder_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    fs::create_dir_all(&config).unwrap();
    fs::write(dir.path().join("options.txt"), "secret").unwrap();
    fs::write(config.join("run.sh"), "x").unwrap();
    assert!(read_config_file(&config, "../options.txt").is_err());
    assert!(read_config_file(&config, "run.sh").is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.path().join("options.txt"), config.join("link.txt")).unwrap();
        assert!(read_config_file(&config, "link.txt").is_err());
        assert!(write_config_file(&config, "link.txt", "secret", "x").is_err());
    }
}
