use chrono::{FixedOffset, MappedLocalTime, NaiveDate, NaiveDateTime, TimeZone};
use noriskclient_launcher_v3_lib::utils::clip_markers::*;

const ME: &str = "Steve_01";

fn zone() -> FixedOffset {
    FixedOffset::east_opt(3_600).unwrap()
}

fn at(day: u32, hour: u32, minute: u32, second: u32) -> i64 {
    zone().with_ymd_and_hms(2026, 3, day, hour, minute, second).unwrap().timestamp_millis()
}

fn read(message: &str) -> Option<(MarkerKind, Option<String>)> {
    Texts::of(ME).unwrap().read(message)
}

fn kind(message: &str) -> Option<MarkerKind> {
    read(message).map(|(kind, _)| kind)
}

fn line(clock: &str, message: &str) -> String {
    format!("[{clock}] [Render thread/INFO]: [System] [CHAT] {message}\n")
}

fn found(log: &str, written: i64, recorded: Recorded) -> Found {
    find(log.as_bytes(), written, written + 500, recorded, &Texts::of(ME).unwrap(), &zone())
}

fn seconds(found: &Found) -> Vec<f64> {
    found.markers.iter().map(|marker| marker.at_seconds).collect()
}

#[test]
fn own_deaths_are_recognised_in_english_and_german() {
    for (message, label) in [
        ("Steve_01 died", None),
        ("Steve_01 fell from a high place", None),
        ("Steve_01 was slain by Zombie", Some("Zombie")),
        ("Steve_01 was slain by Alex using [Sharp Thing]", Some("Alex")),
        ("Steve_01 was shot by Wither Skeleton", Some("Wither Skeleton")),
        ("Steve_01 was killed by magic", None),
        ("Steve_01 was killed by Witch using magic", Some("Witch")),
        ("Steve_01 drowned whilst trying to escape Alex", Some("Alex")),
        ("Steve_01 drowned while trying to escape Alex", Some("Alex")),
        ("Alex showed Steve_01 that not just the floor is lava", Some("Alex")),
        ("Steve_01 wurde von Alex mit [Schwert] erschlagen", Some("Alex")),
        ("Steve_01 fiel aus zu großer Höhe", None),
        ("Steve_01 wurde beim Versuch, Alex zu verletzen, getötet", Some("Alex")),
        ("Steve_01 was shot by Steve_01", Some("Steve_01")),
    ] {
        assert_eq!(read(message), Some((MarkerKind::Death, label.map(str::to_string))), "{message}");
    }
}

#[test]
fn own_kills_are_recognised_and_name_the_other_player() {
    for message in [
        "Alex was slain by Steve_01",
        "Alex was slain by Steve_01 using [Netherite Sword]",
        "Alex was doomed to fall by Steve_01",
        "Alex hit the ground too hard while trying to escape Steve_01",
        "Alex went off with a bang due to a firework fired from [Crossbow] by Steve_01",
        "Alex wurde von Steve_01 erschossen",
    ] {
        assert_eq!(read(message), Some((MarkerKind::Kill, Some("Alex".into()))), "{message}");
    }
}

#[test]
fn advancements_carry_their_title() {
    assert_eq!(
        read("Steve_01 has made the advancement [Stone Age]"),
        Some((MarkerKind::Advancement, Some("Stone Age".into())))
    );
    assert_eq!(kind("Steve_01 hat den Fortschritt [Steinzeit] erzielt"), Some(MarkerKind::Advancement));
    assert_eq!(kind("Alex has made the advancement [Stone Age]"), None);
}

#[test]
fn chat_other_players_and_look_alikes_are_not_events() {
    for message in [
        "<Alex> Steve_01 was slain by Alex",
        "<Steve_01> Alex was slain by Steve_01",
        "Alex: Steve_01 died",
        "Steve_01: died",
        "Steve_01 » Alex was slain by Steve_01",
        "[VIP] Alex: Bob was slain by Steve_01",
        "[Alex -> me] Steve_01 died",
        "Alex was slain by Bob",
        "Alex was slain by Bob using [Steve_01]",
        "Alex was slain by Steve_012",
        "Alex was slain by xSteve_01",
        "NotSteve_01 died",
        "Steve_01 died again and again",
        "Steve_01 was slain",
        "lol Alex was slain by Steve_01",
        "Alex was slain by Steve_01 lol",
        "Alex was slain by Steve_01 using hacks",
        "Steve_01 joined the game",
        "steve_01 died",
        "",
    ] {
        assert_eq!(kind(message), None, "{message}");
    }
}

#[test]
fn an_unusual_label_is_left_out() {
    assert_eq!(read("Steve_01 was slain by https://example.com/x"), Some((MarkerKind::Death, None)));
    let long = "Steve_01 was slain by A very long name somebody gave to a zombie";
    assert_eq!(read(long), Some((MarkerKind::Death, None)));
}

#[test]
fn a_name_that_is_not_a_minecraft_name_finds_nothing() {
    for name in ["", "a b", ".*", "abcdefghijklmnopq", "Jürgen"] {
        assert!(Texts::of(name).is_none(), "{name}");
    }
}

#[test]
fn the_time_in_the_clip_follows_from_the_clock_in_the_log() {
    let recorded = Recorded { start_ms: at(5, 12, 0, 0) + 250, end_ms: at(5, 12, 0, 30) };
    let log = [
        line("11:59:59", "Steve_01 died"),
        line("12:00:00", "Steve_01 drowned"),
        line("12:00:05", "Alex was slain by Steve_01"),
        line("12:00:05", "Bob was slain by Steve_01"),
        line("12:00:10", "<Alex> Steve_01 died"),
        line("12:00:30", "Steve_01 was slain by Zombie"),
        line("12:00:31", "Steve_01 died"),
    ]
    .concat();
    let found = found(&log, at(5, 12, 0, 31), recorded);
    assert_eq!(seconds(&found), vec![4.75, 4.75, 29.75]);
    assert_eq!(found.markers[0].label.as_deref(), Some("Alex"));
    assert_eq!(found.markers[1].label.as_deref(), Some("Bob"));
    assert_eq!(found.markers[2].kind, MarkerKind::Death);
}

#[test]
fn a_clip_across_midnight_keeps_both_sides() {
    let recorded = Recorded { start_ms: at(5, 23, 59, 50), end_ms: at(6, 0, 0, 10) };
    let log = [line("23:59:55", "Steve_01 died"), line("00:00:04", "Steve_01 drowned")].concat();
    assert_eq!(seconds(&found(&log, at(6, 0, 0, 4), recorded)), vec![5.0, 14.0]);
}

#[test]
fn the_same_clock_time_on_an_earlier_day_does_not_count() {
    let recorded = Recorded { start_ms: at(6, 12, 0, 0), end_ms: at(6, 12, 0, 30) };
    let idle = line("12:00:10", "Steve_01 died");
    assert_eq!(seconds(&found(&idle, at(5, 12, 0, 10), recorded)), Vec::<f64>::new());

    let two_days = [
        line("12:00:10", "Steve_01 died"),
        line("23:00:00", "hello"),
        line("11:00:00", "hello"),
        line("12:00:20", "Steve_01 drowned"),
    ]
    .concat();
    assert_eq!(seconds(&found(&two_days, at(6, 12, 0, 20), recorded)), vec![20.0]);
}

#[test]
fn a_game_that_lives_in_another_time_zone_gives_no_markers() {
    let recorded = Recorded { start_ms: at(5, 12, 0, 0), end_ms: at(5, 12, 0, 30) };
    for clock in ["11:00:10", "13:00:10", "11:30:10"] {
        let log = [line(clock, "Steve_01 died")].concat();
        assert!(found(&log, at(5, 12, 0, 10), recorded).markers.is_empty(), "{clock}");
    }
}

#[test]
fn a_log_that_jumps_backwards_is_only_trusted_after_the_jump() {
    let recorded = Recorded { start_ms: at(5, 12, 0, 0), end_ms: at(5, 12, 0, 30) };
    let log = [
        line("12:00:05", "Steve_01 died"),
        line("14:00:00", "clock was changed"),
        line("12:00:10", "Steve_01 drowned"),
    ]
    .concat();
    assert_eq!(seconds(&found(&log, at(5, 12, 0, 10), recorded)), vec![10.0]);
}

#[test]
fn threads_that_write_slightly_out_of_order_are_fine() {
    let recorded = Recorded { start_ms: at(5, 12, 0, 0), end_ms: at(5, 12, 0, 30) };
    let log = [
        line("12:00:05", "Steve_01 died"),
        line("12:00:07", "Steve_01 drowned"),
        line("12:00:06", "Steve_01 blew up"),
    ]
    .concat();
    assert_eq!(seconds(&found(&log, at(5, 12, 0, 7), recorded)), vec![5.0, 6.0, 7.0]);
}

#[test]
fn all_known_log_layouts_are_read() {
    let recorded = Recorded { start_ms: at(5, 12, 0, 0), end_ms: at(5, 12, 0, 30) };
    for (text, seconds_in) in [
        ("[12:00:05] [Client thread/INFO]: [CHAT] Steve_01 died\r\n", 5.0),
        ("[12:00:05] [Render thread/INFO] (Minecraft) [System] [CHAT] Steve_01 died\n", 5.0),
        (
            "[05Mar2026 12:00:05.250] [Render thread/INFO] [net.minecraft.client.gui.components.ChatComponent/]: [System] [CHAT] Steve_01 died\n",
            5.25,
        ),
        ("\u{1b}[32m[12:00:05] [Render thread/INFO]: [CHAT] Steve_01 died\u{1b}[m\n", 5.0),
        ("[12:00:05] [Render thread/INFO]: [CHAT] §cSteve_01§r died\n", 5.0),
    ] {
        assert_eq!(seconds(&found(text, at(5, 12, 0, 5), recorded)), vec![seconds_in], "{text}");
    }
}

#[test]
fn only_system_messages_of_the_chat_count() {
    let recorded = Recorded { start_ms: at(5, 12, 0, 0), end_ms: at(5, 12, 0, 30) };
    for text in [
        "[12:00:05] [Render thread/INFO]: [Not Secure] [CHAT] Steve_01 died\n",
        "[12:00:05] [Server thread/INFO]: Steve_01 died\n",
        "[12:00:05] [Render thread/INFO]: somebody: [CHAT] Steve_01 died\n",
        "[12:00:05] [Render thread/INFO]: [CHAT] <Alex> [CHAT] Steve_01 died\n",
        "[CHAT] Steve_01 died\n",
        "Steve_01 died\n",
    ] {
        assert!(found(text, at(5, 12, 0, 5), recorded).markers.is_empty(), "{text}");
    }
}

#[test]
fn umlauts_survive_a_log_that_is_not_utf_8() {
    let recorded = Recorded { start_ms: at(5, 12, 0, 0), end_ms: at(5, 12, 0, 30) };
    let log: Vec<u8> = line("12:00:05", "Steve_01 wurde von Alex getötet").chars().map(|c| c as u8).collect();
    assert!(std::str::from_utf8(&log).is_err());
    let written = at(5, 12, 0, 5);
    let found = find(&log, written, written, recorded, &Texts::of(ME).unwrap(), &zone());
    assert_eq!(found.markers.len(), 1);
}

#[derive(Clone)]
struct ClockChange;

impl ClockChange {
    fn summer_ends() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 10, 25).unwrap().and_hms_opt(1, 0, 0).unwrap()
    }
    fn offset(hours: i32) -> FixedOffset {
        FixedOffset::east_opt(hours * 3_600).unwrap()
    }
}

impl TimeZone for ClockChange {
    type Offset = FixedOffset;
    fn from_offset(_: &FixedOffset) -> Self {
        ClockChange
    }
    fn offset_from_local_date(&self, date: &NaiveDate) -> MappedLocalTime<FixedOffset> {
        self.offset_from_local_datetime(&date.and_hms_opt(0, 0, 0).unwrap())
    }
    fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> MappedLocalTime<FixedOffset> {
        let from = Self::summer_ends() + chrono::TimeDelta::hours(1);
        let to = Self::summer_ends() + chrono::TimeDelta::hours(2);
        if *local < from {
            MappedLocalTime::Single(Self::offset(2))
        } else if *local >= to {
            MappedLocalTime::Single(Self::offset(1))
        } else {
            MappedLocalTime::Ambiguous(Self::offset(2), Self::offset(1))
        }
    }
    fn offset_from_utc_date(&self, date: &NaiveDate) -> FixedOffset {
        self.offset_from_utc_datetime(&date.and_hms_opt(0, 0, 0).unwrap())
    }
    fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> FixedOffset {
        Self::offset(if *utc < Self::summer_ends() { 2 } else { 1 })
    }
}

#[test]
fn the_hour_that_happens_twice_gives_no_markers_but_the_next_one_does() {
    let texts = Texts::of(ME).unwrap();
    let ends = ClockChange::summer_ends().and_utc().timestamp_millis();
    let log = [line("02:59:58", "Steve_01 died"), line("03:00:02", "Steve_01 drowned")].concat();
    let recorded = Recorded { start_ms: ends + 3_590_000, end_ms: ends + 3_610_000 };
    let found = find(log.as_bytes(), ends + 3_602_000, ends + 3_602_500, recorded, &texts, &ClockChange);
    assert_eq!(seconds(&found), vec![12.0]);
}

#[test]
fn a_nonsense_length_gives_no_time_span() {
    for seconds in [f64::NAN, f64::INFINITY, 0.0, -1.0, 1e9] {
        assert_eq!(Recorded::until(at(5, 12, 0, 0), seconds), None);
    }
    assert_eq!(Recorded::until(i64::MIN, 10.0), None);
    let until = Recorded::until(10_000, 2.5).unwrap();
    assert_eq!((until.start_ms, until.end_ms), (7_500, 10_000));
}

#[test]
fn only_the_end_of_a_huge_log_is_read_and_never_half_a_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("latest.log");
    std::fs::write(&path, "first line\nsecond line\nthird\n").unwrap();
    assert_eq!(read_tail(&path, 10).unwrap().0, b"third\n");
    assert_eq!(read_tail(&path, 3).unwrap().0, b"");
    assert_eq!(read_tail(&path, 500).unwrap().0, b"first line\nsecond line\nthird\n");
    assert!(read_tail(dir.path(), 10).is_err());
}

#[test]
fn the_log_that_reaches_back_to_the_start_of_the_clip_wins() {
    let dir = tempfile::tempdir().unwrap();
    let now = chrono::Utc::now().timestamp_millis() / 1_000 * 1_000;
    let clock = |ms: i64| zone().timestamp_millis_opt(ms).unwrap().format("%H:%M:%S").to_string();
    let rotated = dir.path().join("rotated.log");
    let whole = dir.path().join("whole.log");
    let missing = dir.path().join("missing.log");
    std::fs::write(&rotated, line(&clock(now - 1_000), "Steve_01 died")).unwrap();
    std::fs::write(
        &whole,
        [
            line(&clock(now - 40_000), "hello"),
            line(&clock(now - 20_000), "Alex was slain by Steve_01"),
            line(&clock(now - 1_000), "Steve_01 died"),
        ]
        .concat(),
    )
    .unwrap();
    let recorded = Recorded { start_ms: now - 30_000, end_ms: now };
    let look = |logs: &[std::path::PathBuf], name: &str| search(logs, now + 500, recorded, name, &zone()).len();
    assert_eq!(look(&[missing.clone(), rotated.clone(), whole.clone()], ME), 2);
    assert_eq!(look(&[whole.clone(), rotated.clone()], ME), 2);
    assert_eq!(look(&[missing.clone(), rotated], ME), 1);
    assert_eq!(look(&[missing], ME), 0);
    assert_eq!(look(&[whole], "not a name"), 0);
}
