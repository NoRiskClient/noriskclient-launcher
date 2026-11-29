use noriskclient_launcher_v3_lib::utils::game_detect::*;

#[test]
fn a_plain_title_is_kept() {
    assert_eq!(
        display_name("Rocket League", "rocketleague.exe"),
        "Rocket League"
    );
}

#[test]
fn what_follows_a_separator_is_dropped() {
    assert_eq!(
        display_name("Deep Rock Galactic — Hazard 4", "fsd.exe"),
        "Deep Rock Galactic",
    );
    assert_eq!(
        display_name("Minecraft 1.21 - Singleplayer", "javaw.exe"),
        "Minecraft 1.21",
    );
}

#[test]
fn a_hyphen_inside_a_name_is_left_alone() {
    assert_eq!(
        display_name("Counter-Strike 2 | de_dust2 | 12-4", "cs2.exe"),
        "Counter-Strike 2",
    );
    assert_eq!(display_name("Half-Life 2", "hl2.exe"), "Half-Life 2");
}

#[test]
fn a_title_that_is_only_noise_falls_back_to_the_executable() {
    assert_eq!(display_name("", "rocketleague.exe"), "rocketleague");
    assert_eq!(display_name("  ", "fsd.exe"), "fsd");
}

#[test]
fn a_title_starting_with_a_separator_keeps_the_whole_thing() {
    assert_eq!(display_name("- Untitled", "thing.exe"), "- Untitled");
}

#[test]
fn a_very_long_title_is_cut_to_something_a_row_can_show() {
    let long = "A".repeat(200);
    assert_eq!(display_name(&long, "game.exe").chars().count(), 60);
}

#[test]
fn the_filter_list_is_lowercase_because_that_is_what_it_is_matched_against() {
    for program in NOT_PROGRAMS {
        assert_eq!(
            *program,
            program.to_lowercase(),
            "{program} would never match"
        );
    }
}
