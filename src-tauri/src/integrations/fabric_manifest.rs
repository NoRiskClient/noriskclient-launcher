use crate::utils::file_utils::read_zip_entry_bytes;
use async_zip::tokio::read::seek::ZipFileReader;
use semver::{Prerelease, Version};
use serde::Deserialize;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::Path;

const MANIFEST_FILE: &str = "fabric.mod.json";

#[derive(Deserialize, Debug, Clone)]
pub struct FabricManifest {
    id: String,
    version: String,
    #[serde(default)]
    provides: Vec<String>,
    #[serde(default)]
    depends: HashMap<String, VersionPredicate>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(untagged)]
enum VersionPredicate {
    Single(String),
    AnyOf(Vec<String>),
}

impl VersionPredicate {
    fn accepts(&self, version: &Version) -> bool {
        match self {
            Self::Single(terms) => all_terms_accept(terms, version),
            Self::AnyOf(alternatives) => alternatives
                .iter()
                .any(|terms| all_terms_accept(terms, version)),
        }
    }
}

impl FabricManifest {
    pub fn parse(content: &str) -> Option<Self> {
        serde_json::from_str(content).ok()
    }

    pub async fn read(jar: &Path) -> Option<Self> {
        let file = tokio::fs::File::open(jar).await.ok()?;
        let mut zip = ZipFileReader::with_tokio(tokio::io::BufReader::new(file))
            .await
            .ok()?;
        let index = zip.file().entries().iter().position(|entry| {
            entry
                .filename()
                .as_str()
                .is_ok_and(|name| name == MANIFEST_FILE)
        })?;
        let bytes = read_zip_entry_bytes(&mut zip, index, MANIFEST_FILE)
            .await
            .ok()?;
        Self::parse(&String::from_utf8_lossy(&bytes))
    }

    pub fn rejects(&self, dependency: &FabricManifest) -> bool {
        let Some(version) = parse_version(&dependency.version) else {
            return false;
        };
        std::iter::once(&dependency.id)
            .chain(&dependency.provides)
            .filter_map(|id| self.depends.get(id))
            .any(|predicate| !predicate.accepts(&version))
    }

    pub fn is_newer_than(&self, other: &FabricManifest) -> bool {
        is_newer_version(&self.version, &other.version) == Some(true)
    }
}

pub fn is_newer_version(version: &str, other: &str) -> Option<bool> {
    let order = parse_version(version)?.cmp_precedence(&parse_version(other)?);
    Some(order == Ordering::Greater)
}

fn all_terms_accept(terms: &str, version: &Version) -> bool {
    terms
        .split_whitespace()
        .all(|term| term_accepts(term, version).unwrap_or(true))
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
