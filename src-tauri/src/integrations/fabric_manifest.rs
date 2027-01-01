use crate::utils::file_utils::read_zip_entry_bytes;
use crate::utils::mod_config::ModLinks;
use async_zip::tokio::read::seek::ZipFileReader;
use semver::{Prerelease, Version};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;
use tokio::fs::File;
use tokio::io::{AsyncBufRead, AsyncSeek, BufReader};

const MANIFEST_FILE: &str = "fabric.mod.json";

#[derive(Deserialize, Debug, Clone)]
pub struct FabricManifest {
    id: String,
    version: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    provides: Vec<String>,
    #[serde(default)]
    depends: HashMap<String, VersionPredicate>,
    #[serde(default)]
    breaks: HashMap<String, VersionPredicate>,
    #[serde(default)]
    jars: Vec<NestedJar>,
}

#[derive(Deserialize, Debug, Clone)]
struct NestedJar {
    file: String,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct ModConflict {
    pub name: String,
    pub version: String,
    pub other_name: String,
    pub other_version: String,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(untagged)]
enum VersionPredicate {
    Single(String),
    AnyOf(Vec<String>),
}

impl VersionPredicate {
    fn accepts(&self, version: &Version, if_unreadable: bool) -> bool {
        match self {
            Self::Single(terms) => all_terms_accept(terms, version, if_unreadable),
            Self::AnyOf(alternatives) => alternatives
                .iter()
                .any(|terms| all_terms_accept(terms, version, if_unreadable)),
        }
    }
}

impl FabricManifest {
    pub fn parse(content: &str) -> Option<Self> {
        serde_json::from_str(content).ok()
    }

    pub fn into_links(self) -> ModLinks {
        ModLinks {
            provides: std::iter::once(self.id).chain(self.provides).collect(),
            requires: self.depends.into_keys().collect(),
        }
    }

    pub async fn read(jar: &Path) -> Option<Self> {
        Self::read_from(&mut open_zip(jar).await?).await
    }

    pub async fn read_nested(&self, jar: &Path) -> Vec<Self> {
        let Some(mut zip) = open_zip(jar).await else {
            return Vec::new();
        };
        let mut manifests = Vec::new();
        for nested in &self.jars {
            let Some(bytes) = read_entry(&mut zip, &nested.file).await else {
                continue;
            };
            if let Ok(mut inner) = ZipFileReader::with_tokio(Cursor::new(bytes)).await {
                manifests.extend(Self::read_from(&mut inner).await);
            }
        }
        manifests
    }

    async fn read_from<R: AsyncBufRead + AsyncSeek + Unpin>(
        zip: &mut ZipFileReader<R>,
    ) -> Option<Self> {
        let bytes = read_entry(zip, MANIFEST_FILE).await?;
        Self::parse(&String::from_utf8_lossy(&bytes))
    }

    pub fn fabric_loader(version: String) -> Self {
        Self {
            id: "fabricloader".to_string(),
            version,
            name: Some("Fabric Loader".to_string()),
            provides: Vec::new(),
            depends: HashMap::new(),
            breaks: HashMap::new(),
            jars: Vec::new(),
        }
    }

    pub fn rejects(&self, dependency: &FabricManifest) -> bool {
        dependency.is_matched_by(&self.depends, |predicate, version| {
            !predicate.accepts(version, true)
        })
    }

    fn breaks_with(&self, other: &FabricManifest) -> bool {
        other.is_matched_by(&self.breaks, |predicate, version| {
            predicate.accepts(version, false)
        })
    }

    fn fits(&self, other: &FabricManifest) -> bool {
        !self.rejects(other) && !self.breaks_with(other)
    }

    fn is_matched_by(
        &self,
        predicates: &HashMap<String, VersionPredicate>,
        matches: impl Fn(&VersionPredicate, &Version) -> bool,
    ) -> bool {
        let Some(version) = parse_version(&self.version) else {
            return false;
        };
        std::iter::once(&self.id)
            .chain(&self.provides)
            .filter_map(|id| predicates.get(id))
            .any(|predicate| matches(predicate, &version))
    }

    fn display_name(&self) -> String {
        self.name.clone().unwrap_or_else(|| self.id.clone())
    }

    pub fn is_newer_than(&self, other: &FabricManifest) -> bool {
        is_newer_version(&self.version, &other.version) == Some(true)
    }
}

pub fn find_conflicts(mods: &[FabricManifest], nested: &[FabricManifest]) -> Vec<ModConflict> {
    let copies_of = |id: &str| {
        let id = id.to_string();
        mods.iter().chain(nested).filter(move |entry| entry.id == id)
    };
    let mut conflicts = Vec::new();
    for entry in mods {
        for other in mods.iter().filter(|other| other.id != entry.id) {
            if entry.fits(other) {
                continue;
            }
            let another_copy_fits = copies_of(&entry.id)
                .any(|entry| copies_of(&other.id).any(|other| entry.fits(other)));
            if !another_copy_fits {
                conflicts.push(ModConflict {
                    name: entry.display_name(),
                    version: entry.version.clone(),
                    other_name: other.display_name(),
                    other_version: other.version.clone(),
                });
            }
        }
    }
    conflicts
}

async fn open_zip(jar: &Path) -> Option<ZipFileReader<BufReader<File>>> {
    let file = File::open(jar).await.ok()?;
    ZipFileReader::with_tokio(BufReader::new(file)).await.ok()
}

async fn read_entry<R: AsyncBufRead + AsyncSeek + Unpin>(
    zip: &mut ZipFileReader<R>,
    name: &str,
) -> Option<Vec<u8>> {
    let index = zip
        .file()
        .entries()
        .iter()
        .position(|entry| entry.filename().as_str().is_ok_and(|entry| entry == name))?;
    read_zip_entry_bytes(zip, index, name).await.ok()
}

pub fn is_newer_version(version: &str, other: &str) -> Option<bool> {
    let order = parse_version(version)?.cmp_precedence(&parse_version(other)?);
    Some(order == Ordering::Greater)
}

fn all_terms_accept(terms: &str, version: &Version, if_unreadable: bool) -> bool {
    terms
        .split_whitespace()
        .all(|term| term_accepts(term, version).unwrap_or(if_unreadable))
}

fn term_accepts(term: &str, version: &Version) -> Option<bool> {
    let operator_end = term
        .find(|c| !matches!(c, '<' | '>' | '=' | '~' | '^'))
        .unwrap_or(term.len());
    let (operator, wanted) = term.split_at(operator_end);
    if let Some(fixed) = wildcard_prefix(wanted) {
        let actual = [version.major, version.minor, version.patch];
        return Some(fixed.ok()?.iter().zip(actual).all(|(want, is)| *want == is));
    }

    let wanted = parse_version(wanted)?;
    let order = version.cmp_precedence(&wanted);
    let same_major = version.major == wanted.major;
    match operator {
        "" | "=" => Some(order.is_eq()),
        ">=" => Some(order.is_ge()),
        "<=" => Some(order.is_le()),
        ">" => Some(order.is_gt()),
        "<" => Some(order.is_lt()),
        "~" => Some(order.is_ge() && same_major && version.minor == wanted.minor),
        "^" => Some(order.is_ge() && same_major),
        _ => None,
    }
}

fn wildcard_prefix(wanted: &str) -> Option<Result<Vec<u64>, std::num::ParseIntError>> {
    let parts: Vec<&str> = wanted.split('.').collect();
    let wildcard = parts
        .iter()
        .position(|part| matches!(*part, "*" | "x" | "X"))?;
    Some(parts[..wildcard].iter().map(|part| part.parse()).collect())
}

fn parse_version(text: &str) -> Option<Version> {
    let text = text.split('+').next()?;
    let (core, prerelease) = match text.split_once('-') {
        Some((core, "")) => (core, Prerelease::new("0").ok()?),
        Some((core, prerelease)) => (core, Prerelease::new(prerelease).ok()?),
        None => (text, Prerelease::EMPTY),
    };
    let mut parts = core.split('.').map(|part| part.parse::<u64>().ok());
    let major = parts.next()??;
    let mut version = Version::new(
        major,
        parts.next().unwrap_or(Some(0))?,
        parts.next().unwrap_or(Some(0))?,
    );
    if parts.next().is_some() {
        return None;
    }
    version.pre = prerelease;
    Some(version)
}
