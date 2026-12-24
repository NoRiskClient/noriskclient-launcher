use noriskclient_launcher_v3_lib::minecraft::launch::forge_patcher::unquoted;

#[test]
fn literal_values_of_the_installer_lose_their_quotes() {
    assert_eq!(unquoted("'20190624.152911'"), "20190624.152911");
}

#[test]
fn other_values_of_the_installer_stay_as_they_are() {
    assert_eq!(unquoted("[net.minecraft:client:1.14.3:slim]"), "[net.minecraft:client:1.14.3:slim]");
    assert_eq!(unquoted("/data/client.lzma"), "/data/client.lzma");
    assert_eq!(unquoted("'"), "'");
}
