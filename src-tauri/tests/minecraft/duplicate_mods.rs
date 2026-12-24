use noriskclient_launcher_v3_lib::minecraft::downloads::duplicate_mods::find_shadowed;
use noriskclient_launcher_v3_lib::minecraft::downloads::mod_resolver::TargetMod;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;

const OWN: &str = "curseforge:394468";
const SHARED: &str = "modrinth:AANobbMI";

fn target(dir: &Path, key: &str, mod_ids: &[&str]) -> (String, TargetMod) {
    let filename = format!("{}.jar", key.replace(':', "-"));
    let cache_path = dir.join(&filename);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&cache_path).unwrap());
    zip.start_file("META-INF/neoforge.mods.toml", zip::write::SimpleFileOptions::default())
        .unwrap();
    for id in mod_ids {
        writeln!(zip, "[[mods]]\nmodId = \"{id}\"").unwrap();
    }
    zip.finish().unwrap();
    (key.to_string(), TargetMod { filename, cache_path, sha1: None })
}

fn shadowed(own_ids: &[&str], shared_ids: &[&str]) -> HashMap<String, String> {
    let dir = tempfile::tempdir().unwrap();
    let mods = HashMap::from([
        target(dir.path(), OWN, own_ids),
        target(dir.path(), SHARED, shared_ids),
    ]);
    find_shadowed(
        &mods,
        &HashSet::from([SHARED.to_string()]),
        &HashSet::from([OWN.to_string()]),
    )
}

#[test]
fn the_mod_of_the_profile_replaces_the_same_mod_from_another_platform() {
    let expected = HashMap::from([(SHARED.to_string(), "curseforge-394468.jar".to_string())]);
    assert_eq!(shadowed(&["sodium"], &["sodium"]), expected);
}

#[test]
fn different_mods_stay() {
    assert!(shadowed(&["sodium"], &["lithium"]).is_empty());
}

#[test]
fn a_shared_jar_with_a_further_mod_stays() {
    assert!(shadowed(&["sodium"], &["sodium", "extra"]).is_empty());
}

#[test]
fn a_shared_jar_without_readable_ids_stays() {
    assert!(shadowed(&["sodium"], &[]).is_empty());
}
