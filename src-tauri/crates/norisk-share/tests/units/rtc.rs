use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use norisk_share::test_api::{unspecified, Signal};

fn signal(http_base: &str) -> Result<Signal, String> {
    Signal::new(http_base, "room", "share", "t")
}

#[test]
fn share_hosts_may_be_ipv4_or_ipv6_literals() {
    let address = |http_base| signal(http_base).unwrap().server_addr();
    assert_eq!(address("http://127.0.0.1:8211"), Ok(Ipv4Addr::LOCALHOST.into()));
    assert_eq!(address("http://[::1]:8211/"), Ok(Ipv6Addr::LOCALHOST.into()));
    assert_eq!(address("https://[::1]"), Ok(Ipv6Addr::LOCALHOST.into()));
    assert_eq!(unspecified(Ipv6Addr::LOCALHOST.into()), IpAddr::from(Ipv6Addr::UNSPECIFIED));
}

#[test]
fn only_this_computer_may_be_reached_without_https() {
    for allowed in ["https://share.test", "https://share.test:8443/eu/", "https://10.0.0.1", "http://localhost:8211", "http://127.0.0.1:8211"] {
        assert!(signal(allowed).is_ok(), "{allowed} refused");
    }
    for refused in ["http://share.test", "http://10.0.0.1:8211", "http://localhost.share.test", "ftp://127.0.0.1", "file:///share", "not a url", ""] {
        assert!(signal(refused).is_err(), "{refused} allowed");
    }
}

#[test]
fn a_share_server_address_carries_nothing_but_host_and_path() {
    for refused in ["https://user@share.test", "https://:secret@share.test", "https://share.test/?a=b", "https://share.test/#a"] {
        assert!(signal(refused).is_err(), "{refused} allowed");
    }
}

#[test]
fn signal_urls_carry_the_role() {
    let signal = signal("https://share.test:8211/").unwrap();
    assert_eq!(signal.offer_url, "https://share.test:8211/share/room/offer?role=share");
    assert_eq!(signal.leave_url, "https://share.test:8211/share/room/leave?role=share");
    assert_eq!(signal.authorization, "Bearer t");
}
