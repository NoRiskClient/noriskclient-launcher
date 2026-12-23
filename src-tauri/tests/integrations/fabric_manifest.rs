use noriskclient_launcher_v3_lib::integrations::fabric_manifest::*;

fn library(version: &str) -> FabricManifest {
    FabricManifest::parse(&format!(
        r#"{{"schemaVersion":1,"id":"fabric-api","version":"{version}","provides":["fabric"]}}"#
    ))
    .unwrap()
}

fn mod_requiring(id: &str, predicate: &str) -> FabricManifest {
    FabricManifest::parse(&format!(
        r#"{{"schemaVersion":1,"id":"bclib","version":"26.201.2","depends":{{"{id}":{predicate}}}}}"#
    ))
    .unwrap()
}

fn rejects(predicate: &str, version: &str) -> bool {
    mod_requiring("fabric-api", predicate).rejects(&library(version))
}

#[test]
fn an_older_library_than_required_is_rejected() {
    assert!(rejects(r#"">=0.155.0""#, "0.152.2+26.2"));
    assert!(!rejects(r#"">=0.155.0""#, "0.155.0+26.2"));
    assert!(!rejects(r#"">=0.155.0""#, "0.161.2+26.2"));
}

#[test]
fn every_term_of_a_range_counts_and_one_alternative_is_enough() {
    assert!(rejects(r#"">=1.2 <2.0-""#, "2.0.0-beta.1"));
    assert!(!rejects(r#"">=1.2 <2.0-""#, "1.9.4"));
    assert!(!rejects(r#"["1.0.x", "~1.4.2"]"#, "1.4.9"));
    assert!(rejects(r#"["1.0.x", "~1.4.2"]"#, "1.5.0"));
    assert!(!rejects(r#""^1.4""#, "1.9.0"));
    assert!(rejects(r#""^1.4""#, "2.0.0"));
}

#[test]
fn a_library_is_also_found_by_the_ids_it_provides() {
    assert!(mod_requiring("fabric", r#"">=0.155.0""#).rejects(&library("0.152.2")));
    assert!(!mod_requiring("cloth-config", r#"">=99""#).rejects(&library("0.152.2")));
}

#[test]
fn unreadable_versions_and_wildcards_reject_nothing() {
    assert!(!rejects(r#""*""#, "0.152.2"));
    assert!(!rejects(r#"">=release-7""#, "0.152.2"));
    assert!(!rejects(r#"">=0.155.0""#, "${version}"));
    assert!(!rejects(r#"">=0.155.0""#, "1.2.3.4"));
}

#[test]
fn newer_versions_are_told_apart_without_the_build_suffix() {
    assert_eq!(is_newer_version("0.155.0+26.2", "0.152.2+26.2"), Some(true));
    assert_eq!(
        is_newer_version("0.155.0+26.2", "0.155.0+26.1"),
        Some(false)
    );
    assert_eq!(is_newer_version("mc26.2-0.8.0", "0.7.0"), None);
    assert!(library("0.155.0").is_newer_than(&library("0.152.2")));
    assert!(!library("0.152.2").is_newer_than(&library("0.155.0")));
}

fn manifest(id: &str, version: &str, rules: &str) -> FabricManifest {
    FabricManifest::parse(&format!(r#"{{"id":"{id}","version":"{version}"{rules}}}"#)).unwrap()
}

fn sodium(version: &str, broken_iris: &str) -> FabricManifest {
    manifest(
        "sodium",
        version,
        &format!(r#","breaks":{{"iris":"<={broken_iris}","canvas":"*"}}"#),
    )
}

fn needs(id: &str, version: &str, rules: &str) -> FabricManifest {
    manifest(id, version, &format!(r#","depends":{{{rules}}}"#))
}

fn conflict_names(mods: &[FabricManifest], nested: &[FabricManifest]) -> Vec<(String, String)> {
    find_conflicts(mods, nested)
        .into_iter()
        .map(|conflict| (conflict.name, conflict.other_name))
        .collect()
}

fn pair(name: &str, other: &str) -> (String, String) {
    (name.to_string(), other.to_string())
}

#[test]
fn updated_sodium_addons_do_not_fit_the_older_sodium() {
    let mods = [
        sodium("0.9.2+mc26.2", "1.11.2"),
        needs("iris", "1.11.2+mc26.2", r#""sodium":["0.9.x"]"#),
        needs(
            "sodium-extra",
            "0.9.6+mc26.2",
            r#""fabricloader":">=0.20.1","sodium":"0.9.4+mc26.2""#,
        ),
        needs("reeses-sodium-options", "2.2.9+mc26.2", r#""sodium":"=0.9.4+mc26.2""#),
        FabricManifest::fabric_loader("0.19.5".to_string()),
    ];
    assert_eq!(
        conflict_names(&mods, &[]),
        [
            pair("sodium", "iris"),
            pair("sodium-extra", "sodium"),
            pair("sodium-extra", "Fabric Loader"),
            pair("reeses-sodium-options", "sodium"),
        ]
    );
}

#[test]
fn mods_that_fit_each_other_are_left_alone() {
    let mods = [
        sodium("0.9.2+mc26.2", "1.11.2"),
        needs("iris", "1.11.4+mc26.2", r#""sodium":["0.9.x"]"#),
        needs("sodium-extra", "0.9.5+mc26.2", r#""sodium":"0.9.2+mc26.2""#),
        needs("lithium", "0.25.3", r#""not-installed":">=2""#),
        FabricManifest::fabric_loader("0.20.1".to_string()),
    ];
    assert!(find_conflicts(&mods, &[]).is_empty());
}

#[test]
fn a_fitting_copy_inside_another_mod_solves_the_conflict() {
    let mods = [
        needs("addon", "1.0.0", r#""library":">=2""#),
        manifest("library", "1.0.0", ""),
    ];
    assert_eq!(conflict_names(&mods, &[]), [pair("addon", "library")]);
    assert!(find_conflicts(&mods, &[manifest("library", "2.1.0", "")]).is_empty());
}

#[test]
fn an_unreadable_version_rule_breaks_nothing() {
    let mods = [
        manifest("sodium", "0.9.2", r#","breaks":{"iris":"<=release-7"}"#),
        manifest("iris", "1.11.4", ""),
    ];
    assert!(find_conflicts(&mods, &[]).is_empty());
}
