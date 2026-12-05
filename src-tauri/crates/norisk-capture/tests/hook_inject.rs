#![cfg(windows)]

use norisk_capture::capture::hook::inject::*;


#[test]
fn programs_a_capture_hook_has_no_business_in_are_refused() {
    for exe in ["chrome.exe", "Discord.exe", "steam.exe", "explorer.exe", "lsass.exe"] {
        assert!(is_never_hooked(exe), "{exe} should be refused");
    }
}

#[test]
fn games_are_left_alone() {
    for exe in ["javaw.exe", "RocketLeague.exe", "cs2.exe", "Minecraft.Windows.exe"] {
        assert!(!is_never_hooked(exe), "{exe} should be allowed");
    }
}

#[test]
fn the_match_ignores_case_and_the_extension() {
    assert!(is_never_hooked("CHROME.EXE"));
    assert!(is_never_hooked("chrome"));
}

#[test]
fn a_name_that_merely_contains_a_refused_one_is_allowed() {
    assert!(!is_never_hooked("chromelike.exe"));
    assert!(!is_never_hooked("mysteam.exe"));
}
