use async_zip::tokio::read::seek::ZipFileReader;
use futures::AsyncReadExt;
use serde_json::Value;
use std::path::Path;
use tokio::fs::File;
use tokio::io::BufReader;

// Hand-added mods are untrusted: a small archive can unpack to gigabytes, and the values end up in the UI.
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
const MAX_VALUE_CHARS: usize = 100;

/// What a Fabric mod says about itself in its `fabric.mod.json`.
#[derive(Debug, Default)]
pub struct FabricManifest {
    pub name: Option<String>,
    pub version: Option<String>,
}

/// Reads the `fabric.mod.json` of a mod. Returns `None` if the file is not a readable Fabric mod.
pub async fn read_fabric_manifest(path: &Path) -> Option<FabricManifest> {
    let file = File::open(path).await.ok()?;
    let mut zip = ZipFileReader::with_tokio(BufReader::new(file)).await.ok()?;
    let index = zip
        .file()
        .entries()
        .iter()
        .position(|entry| matches!(entry.filename().as_str(), Ok("fabric.mod.json")))?;

    let mut raw = Vec::new();
    let reader = zip.reader_with_entry(index).await.ok()?;
    reader
        .take(MAX_MANIFEST_BYTES)
        .read_to_end(&mut raw)
        .await
        .ok()?;
    let manifest: Value = serde_json::from_slice(&raw).ok()?;

    Some(FabricManifest {
        name: text(&manifest, "name"),
        version: text(&manifest, "version"),
    })
}

fn text(manifest: &Value, key: &str) -> Option<String> {
    let value = manifest.get(key)?.as_str()?.trim();
    (!value.is_empty()).then(|| value.chars().take(MAX_VALUE_CHARS).collect())
}
