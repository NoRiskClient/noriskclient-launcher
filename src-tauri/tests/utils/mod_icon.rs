use noriskclient_launcher_v3_lib::utils::mod_icon::declared_icon_path;

#[test]
fn fabric_icon_string_is_used() {
    let json = r#"{"id":"nrc","icon":"assets/nrc/icon.png"}"#;
    assert_eq!(declared_icon_path("fabric.mod.json", json).as_deref(), Some("assets/nrc/icon.png"));
}

#[test]
fn fabric_icon_map_picks_largest_size() {
    let json = r#"{"icon":{"16":"small.png","128":"big.png","64":"mid.png"}}"#;
    assert_eq!(declared_icon_path("fabric.mod.json", json).as_deref(), Some("big.png"));
}

#[test]
fn quilt_icon_is_read_from_metadata() {
    let json = r#"{"quilt_loader":{"metadata":{"icon":"/assets/q/icon.png"}}}"#;
    assert_eq!(declared_icon_path("quilt.mod.json", json).as_deref(), Some("assets/q/icon.png"));
}

#[test]
fn forge_logo_file_is_read() {
    let toml = "modLoader=\"javafml\"\n[[mods]]\nmodId=\"x\"\nlogoFile = \"logo.png\" # comment\n";
    assert_eq!(declared_icon_path("META-INF/mods.toml", toml).as_deref(), Some("logo.png"));
}

#[test]
fn missing_or_non_png_icon_gives_none() {
    assert_eq!(declared_icon_path("fabric.mod.json", r#"{"id":"x"}"#), None);
    assert_eq!(declared_icon_path("fabric.mod.json", r#"{"icon":"icon.jpg"}"#), None);
    assert_eq!(declared_icon_path("fabric.mod.json", "not json"), None);
}
