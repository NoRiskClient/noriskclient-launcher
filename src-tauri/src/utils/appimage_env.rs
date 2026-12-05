use std::ffi::OsString;

use once_cell::sync::Lazy;

type Override = (OsString, Option<OsString>);

static HOST_OVERRIDES: Lazy<Vec<Override>> = Lazy::new(|| {
    if std::env::var_os("APPIMAGE").is_none() {
        return Vec::new();
    }
    let Some(appdir) = std::env::var("APPDIR").ok() else {
        return Vec::new();
    };
    overrides(&appdir, std::env::vars_os())
});

fn overrides(appdir: &str, vars: impl Iterator<Item = (OsString, OsString)>) -> Vec<Override> {
    let appdir = appdir.trim_end_matches('/');
    if appdir.is_empty() {
        return Vec::new();
    }
    vars.filter_map(|(key, value)| {
        let text = value.to_str()?;
        if !text.contains(appdir) {
            return None;
        }
        let kept: Vec<&str> = text
            .split(':')
            .filter(|entry| !entry.is_empty() && !entry.starts_with(appdir))
            .collect();
        Some((key, (!kept.is_empty()).then(|| kept.join(":").into())))
    })
    .collect()
}

pub fn restore_host_std(command: &mut std::process::Command) {
    for (key, value) in HOST_OVERRIDES.iter() {
        match value {
            Some(value) => command.env(key, value),
            None => command.env_remove(key),
        };
    }
}

pub fn restore_host_tokio(command: &mut tokio::process::Command) {
    for (key, value) in HOST_OVERRIDES.iter() {
        match value {
            Some(value) => command.env(key, value),
            None => command.env_remove(key),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::overrides;

    #[test]
    fn strips_only_the_appimage_entries() {
        let vars = [
            ("LD_LIBRARY_PATH", "/tmp/.mount_x/usr/lib/:/tmp/.mount_x/usr/lib64"),
            ("XDG_DATA_DIRS", "/tmp/.mount_x/usr/share:/usr/share:/usr/local/share"),
            ("GST_PLUGIN_SYSTEM_PATH_1_0", "/tmp/.mount_x/usr/lib/gstreamer-1.0"),
            ("HOME", "/home/player"),
            ("APPIMAGE", "/home/player/NoRisk.AppImage"),
        ]
        .map(|(key, value)| (key.into(), value.into()));
        let mut found = overrides("/tmp/.mount_x/", vars.into_iter());
        found.sort();
        assert_eq!(
            found,
            vec![
                ("GST_PLUGIN_SYSTEM_PATH_1_0".into(), None),
                ("LD_LIBRARY_PATH".into(), None),
                ("XDG_DATA_DIRS".into(), Some("/usr/share:/usr/local/share".into())),
            ]
        );
    }
}
