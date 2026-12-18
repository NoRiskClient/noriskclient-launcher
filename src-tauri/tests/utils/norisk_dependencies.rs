use noriskclient_launcher_v3_lib::state::profile_state::{ModLoader, NoriskModIdentifier};
use noriskclient_launcher_v3_lib::utils::norisk_dependencies::with_following_modules;

fn module(id: &str) -> NoriskModIdentifier {
    NoriskModIdentifier {
        pack_id: "norisk-prod".to_string(),
        mod_id: id.to_string(),
        game_version: "26.4".to_string(),
        loader: ModLoader::Fabric,
    }
}

fn toggled(entries: &[(&str, bool)], in_pack: impl Fn(&str) -> bool) -> Vec<(String, bool)> {
    let entries: Vec<_> = entries.iter().map(|(id, enabled)| (module(id), *enabled)).collect();
    let mut result: Vec<_> = with_following_modules(&entries, |m| in_pack(&m.mod_id))
        .into_iter()
        .map(|(m, enabled)| (m.mod_id, enabled))
        .collect();
    result.sort();
    result
}

fn all(ids: &[&str], enabled: bool) -> Vec<(String, bool)> {
    ids.iter().map(|id| (id.to_string(), enabled)).collect()
}

#[test]
fn disabling_animations_also_disables_cosmetics() {
    assert_eq!(
        toggled(&[("nrc-animations", false)], |_| true),
        all(&["nrc-animations", "nrc-cosmetics"], false)
    );
}

#[test]
fn disabling_abstraction_disables_every_module() {
    assert_eq!(
        toggled(&[("nrc-abstraction", false)], |_| true),
        all(
            &[
                "nrc-abstraction", "nrc-animations", "nrc-client", "nrc-compat", "nrc-cosmetics",
                "nrc-friends", "nrc-mcreal", "nrc-minigames", "nrc-owolib", "nrc-voicechat",
            ],
            false
        )
    );
}

#[test]
fn enabling_cosmetics_enables_everything_it_needs_and_nothing_else() {
    assert_eq!(
        toggled(&[("nrc-cosmetics", true)], |_| true),
        all(&["nrc-abstraction", "nrc-animations", "nrc-compat", "nrc-cosmetics", "nrc-owolib"], true)
    );
}

#[test]
fn modules_missing_from_the_pack_are_left_alone() {
    assert_eq!(
        toggled(&[("nrc-animations", false)], |id| id != "nrc-cosmetics"),
        all(&["nrc-animations"], false)
    );
}

#[test]
fn mods_without_known_dependencies_only_change_themselves() {
    assert_eq!(toggled(&[("sodium", false)], |_| true), all(&["sodium"], false));
    assert_eq!(toggled(&[("nrc-cosmetics", false)], |_| true), all(&["nrc-cosmetics"], false));
}

#[test]
fn disabling_wins_when_a_batch_contradicts_itself() {
    let result = toggled(&[("nrc-animations", false), ("nrc-cosmetics", true)], |_| true);
    assert!(result.contains(&("nrc-cosmetics".to_string(), false)));
    assert!(result.contains(&("nrc-animations".to_string(), false)));
}
