use noriskclient_launcher_v3_lib::commands::nrc_commands::oauth_link;

#[test]
fn production_links_accounts_on_norisk_gg() {
    assert_eq!(
        oauth_link(false, "discord", "abc"),
        "https://api.norisk.gg/api/v1/core/oauth/discord?token=abc"
    );
}

#[test]
fn experimental_mode_links_accounts_on_the_same_backend_as_every_other_request() {
    for provider in ["discord", "github"] {
        assert_eq!(
            oauth_link(true, provider, "abc"),
            format!("https://api.noriskclient.dev/api/v1/core/oauth/{provider}?token=abc")
        );
    }
}
