use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use norisk_share::test_api::{server_addr, unspecified, Signal};

#[test]
fn share_hosts_may_be_ipv4_or_ipv6_literals() {
    assert_eq!(server_addr("http://127.0.0.1:8211"), Ok(Ipv4Addr::LOCALHOST.into()));
    assert_eq!(server_addr("http://[::1]:8211/"), Ok(Ipv6Addr::LOCALHOST.into()));
    assert_eq!(server_addr("https://[::1]"), Ok(Ipv6Addr::LOCALHOST.into()));
    assert!(server_addr("not a url").is_err());
    assert_eq!(unspecified(Ipv6Addr::LOCALHOST.into()), IpAddr::from(Ipv6Addr::UNSPECIFIED));
}

#[test]
fn signal_urls_carry_the_role() {
    let signal = Signal::new("http://host:8211/", "room", "share", "t");
    assert_eq!(signal.offer_url, "http://host:8211/share/room/offer?role=share");
    assert_eq!(signal.leave_url, "http://host:8211/share/room/leave?role=share");
    assert_eq!(signal.authorization, "Bearer t");
}
