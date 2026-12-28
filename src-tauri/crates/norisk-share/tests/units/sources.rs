use norisk_share::test_api::{bgra_to_rgba, resolve};
use norisk_share::{game_window, list_sources, thumbnail, SourceId};

#[test]
fn a_thread_without_windows_has_no_game_window() {
    assert_eq!(game_window(), None);
    assert!(list_sources(Some(SourceId::Window { hwnd: 1, pid: 1, class: 1 })).iter().all(|s| !s.own));
}

#[test]
fn bgra_turns_into_opaque_rgba() {
    let mut pixels = vec![1, 2, 3, 0, 4, 5, 6, 9];
    bgra_to_rgba(&mut pixels);
    assert_eq!(pixels, vec![3, 2, 1, 255, 6, 5, 4, 255]);
}

#[test]
fn screens_are_listed_after_windows_and_resolve() {
    let sources = list_sources(None);
    let first_screen = sources.iter().position(|s| matches!(s.id, SourceId::Screen(_)));
    if let Some(first) = first_screen {
        assert!(sources[first..].iter().all(|s| matches!(s.id, SourceId::Screen(_))));
        assert!(resolve(sources[first].id).is_some());
        let thumb = thumbnail(sources[first].id, (160, 90)).expect("screen thumbnail");
        assert!(thumb.width <= 160 && thumb.height <= 90);
        assert_eq!(thumb.rgba.len(), (thumb.width * thumb.height * 4) as usize);
    }
}
