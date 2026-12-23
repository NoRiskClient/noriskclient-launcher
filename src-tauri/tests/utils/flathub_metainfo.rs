use semver::Version;

const METAINFO: &str = include_str!("../../../packaging/gg.norisk.NoRiskClientLauncherV3.metainfo.xml");

#[test]
fn releases_are_listed_newest_first_because_flathub_rejects_the_build_otherwise() {
    let versions: Vec<Version> = METAINFO
        .split("<release version=\"")
        .skip(1)
        .map(|entry| entry.split('"').next().unwrap().replace('~', "-"))
        .map(|version| Version::parse(&version).unwrap())
        .collect();

    assert!(!versions.is_empty());
    for pair in versions.windows(2) {
        assert!(pair[0] > pair[1], "{} is listed above {}", pair[0], pair[1]);
    }
}
