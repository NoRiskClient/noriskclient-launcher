use crate::state::profile_state::NoriskModIdentifier;

const MODULE_DEPENDENCIES: &[(&str, &[&str])] = &[
    ("nrc-owolib", &["nrc-abstraction"]),
    ("nrc-animations", &["nrc-abstraction"]),
    ("nrc-compat", &["nrc-abstraction"]),
    ("nrc-client", &["nrc-owolib", "nrc-compat"]),
    ("nrc-cosmetics", &["nrc-animations", "nrc-owolib", "nrc-compat"]),
    ("nrc-friends", &["nrc-owolib", "nrc-compat"]),
    ("nrc-mcreal", &["nrc-owolib", "nrc-compat"]),
    ("nrc-minigames", &["nrc-owolib", "nrc-compat"]),
    ("nrc-voicechat", &["nrc-owolib", "nrc-compat"]),
];

fn direct_dependencies(module: &str) -> Vec<&'static str> {
    MODULE_DEPENDENCIES
        .iter()
        .filter(|(id, _)| *id == module)
        .flat_map(|(_, dependencies)| dependencies.iter().copied())
        .collect()
}

fn direct_dependents(module: &str) -> Vec<&'static str> {
    MODULE_DEPENDENCIES
        .iter()
        .filter(|(_, dependencies)| dependencies.contains(&module))
        .map(|(id, _)| *id)
        .collect()
}

pub fn modules_following(module: &str, enabled: bool) -> Vec<&'static str> {
    let neighbours = if enabled { direct_dependencies } else { direct_dependents };
    let mut found = neighbours(module);
    let mut next = 0;
    while next < found.len() {
        for neighbour in neighbours(found[next]) {
            if !found.contains(&neighbour) {
                found.push(neighbour);
            }
        }
        next += 1;
    }
    found
}

pub fn with_following_modules(
    entries: &[(NoriskModIdentifier, bool)],
    in_pack: impl Fn(&NoriskModIdentifier) -> bool,
) -> Vec<(NoriskModIdentifier, bool)> {
    let mut expanded: Vec<(NoriskModIdentifier, bool)> = Vec::new();
    for wanted in [true, false] {
        for (identifier, enabled) in entries.iter().filter(|(_, enabled)| *enabled == wanted) {
            let following = modules_following(&identifier.mod_id, *enabled)
                .into_iter()
                .map(|module| NoriskModIdentifier { mod_id: module.to_string(), ..identifier.clone() })
                .filter(|module| in_pack(module));
            for module in std::iter::once(identifier.clone()).chain(following) {
                expanded.retain(|(known, _)| *known != module);
                expanded.push((module, *enabled));
            }
        }
    }
    expanded
}
