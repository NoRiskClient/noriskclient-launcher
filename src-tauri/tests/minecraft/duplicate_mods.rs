use noriskclient_launcher_v3_lib::minecraft::downloads::duplicate_mods::{find_older_copies, find_shadowed};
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

const NEOFORGE_FILE: &str = "META-INF/neoforge.mods.toml";

fn older_copies(jars: &[(&str, &str, &str)]) -> Vec<(String, String)> {
    let dir = tempfile::tempdir().unwrap();
    let mods: HashMap<_, _> = jars
        .iter()
        .map(|(filename, metadata_file, content)| {
            let cache_path = dir.path().join(filename);
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&cache_path).unwrap());
            zip.start_file(*metadata_file, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
            zip.finish().unwrap();
            let filename = filename.to_string();
            (format!("local:{filename}"), TargetMod { filename, cache_path, sha1: None })
        })
        .collect();
    let keys = mods.keys().cloned().collect();
    let mut older: Vec<_> = find_older_copies(&mods, &keys)
        .into_iter()
        .map(|(key, winner)| (key.trim_start_matches("local:").to_string(), winner))
        .collect();
    older.sort();
    older
}

fn declared(id: &str, version: &str) -> String {
    format!("[[mods]]\nmodId = \"{id}\"\nversion = \"{version}\"\n[[dependencies.{id}]]\nmodId = \"minecraft\"\n")
}

#[test]
fn the_newest_copy_of_a_mod_replaces_all_others() {
    let old = declared("sodium", "0.8.12-beta.1+mc1.21.1");
    let middle = declared("sodium", "0.8.13+mc1.21.1");
    let new = declared("sodium", "0.8.15+mc1.21.1");
    let found = older_copies(&[
        ("a.jar", NEOFORGE_FILE, &old),
        ("b.jar", NEOFORGE_FILE, &new),
        ("c.jar", NEOFORGE_FILE, &middle),
    ]);
    let replaced_by_b = |name: &str| (name.to_string(), "b.jar".to_string());
    assert_eq!(found, [replaced_by_b("a.jar"), replaced_by_b("c.jar")]);
}

#[test]
fn one_of_two_equal_copies_stays() {
    let same = declared("sodium", "0.8.15+mc1.21.1");
    let found = older_copies(&[("a.jar", NEOFORGE_FILE, &same), ("b.jar", NEOFORGE_FILE, &same)]);
    assert_eq!(found, [("b.jar".to_string(), "a.jar".to_string())]);
}

#[test]
fn the_same_file_from_two_platforms_is_loaded_once() {
    let dir = tempfile::tempdir().unwrap();
    let cache_path = dir.path().join("sodium.jar");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&cache_path).unwrap());
    zip.start_file(NEOFORGE_FILE, zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(declared("sodium", "0.8.15").as_bytes()).unwrap();
    zip.finish().unwrap();
    let mods = [OWN, SHARED]
        .map(|key| (key.to_string(), TargetMod { filename: "sodium.jar".to_string(), cache_path: cache_path.clone(), sha1: None }))
        .into();
    let keys = HashSet::from([OWN.to_string(), SHARED.to_string()]);
    assert_eq!(find_older_copies(&mods, &keys).len(), 1);
}

#[test]
fn copies_without_a_comparable_version_stay() {
    let placeholder = declared("jei", "${file.jarVersion}");
    assert!(older_copies(&[("a.jar", NEOFORGE_FILE, &placeholder), ("b.jar", NEOFORGE_FILE, &placeholder)]).is_empty());
    let unlike = declared("jei", "release-b");
    let known = declared("jei", "19.0.0.1");
    assert!(older_copies(&[("a.jar", NEOFORGE_FILE, &unlike), ("b.jar", NEOFORGE_FILE, &known)]).is_empty());
}

#[test]
fn builds_for_different_loaders_and_jars_with_a_further_mod_stay() {
    let old = declared("sodium", "0.8.13");
    let new = declared("sodium", "0.8.15");
    let with_addon = format!("{new}{}", declared("extra", "1.0.0"));
    assert!(older_copies(&[("a.jar", NEOFORGE_FILE, &old), ("b.jar", "META-INF/mods.toml", &new)]).is_empty());
    assert!(older_copies(&[("a.jar", NEOFORGE_FILE, &old), ("b.jar", NEOFORGE_FILE, &with_addon)]).is_empty());
}
