use crate::utils::download_utils::DownloadUtils;
use crate::utils::hash_utils::calculate_sha1_from_file;
use crate::utils::verified_files;
use log::warn;
use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result};
use std::path::{Path, PathBuf};

const MODULES_MAGIC: u32 = 0xCAFE_DADA;
const MODULES_MAJOR_VERSION: u32 = 1;
const MODULES_HEADER_BYTES: u64 = 28;
const MODULES_INDEX_LIMIT: u64 = 64 * 1024 * 1024;
const CONTENT_OFFSET: u8 = 5;
const COMPRESSED_SIZE: u8 = 6;
const UNCOMPRESSED_SIZE: u8 = 7;
const CHECKSUM_FILE: &str = "classes.sha1";
const SHA1_HEX_LENGTH: usize = 40;
const BUNDLE_SIGNATURE: &str = "_CodeSignature";

const SECURITY_CONFIG: &str = "conf/security/java.security";
const JAVA_8_SECURITY_CONFIG: &str = "lib/security/java.security";

pub async fn find_damage(java_binary: &Path) -> Option<String> {
    let java_binary = java_binary.to_path_buf();
    let lib_dir = match tokio::task::spawn_blocking(move || check_libraries(&java_binary)).await {
        Ok(Ok(lib_dir)) => lib_dir,
        Ok(Err(damage)) => return Some(damage.to_string()),
        Err(e) => return Some(e.to_string()),
    };

    let modules = lib_dir.join("modules");
    if modules.exists() {
        return find_changed_content(&modules).await;
    }
    let class_archive = lib_dir.join("rt.jar");
    if DownloadUtils::is_zip_file_complete(&class_archive).await {
        return find_changed_content(&class_archive).await;
    }
    Some(format!("{} is missing or cut off", class_archive.display()))
}

async fn find_changed_content(classes: &Path) -> Option<String> {
    if is_in_signed_bundle(classes) {
        return None;
    }
    let checksum_file = classes.with_file_name(CHECKSUM_FILE);
    let known_checksum = tokio::fs::read_to_string(&checksum_file)
        .await
        .ok()
        .filter(|text| is_sha1(text));
    if known_checksum.is_some() && verified_files::is_verified(classes, known_checksum.as_deref()).await {
        return None;
    }

    let checksum = match calculate_sha1_from_file(classes).await {
        Ok(checksum) => checksum,
        Err(e) => return Some(format!("{} cannot be read: {}", classes.display(), e)),
    };

    match known_checksum {
        Some(known) if known != checksum => {
            return Some(format!("the content of {} has changed", classes.display()));
        }
        Some(_) => {}
        None => {
            if let Err(e) = tokio::fs::write(&checksum_file, &checksum).await {
                warn!("Could not remember the checksum of {:?}: {}", classes, e);
            }
        }
    }
    verified_files::mark_verified(classes, Some(&checksum)).await;
    None
}

fn is_in_signed_bundle(path: &Path) -> bool {
    path.ancestors().any(|dir| dir.join(BUNDLE_SIGNATURE).is_dir())
}

fn is_sha1(text: &str) -> bool {
    text.len() == SHA1_HEX_LENGTH && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn check_libraries(java_binary: &Path) -> Result<PathBuf> {
    let java_binary = java_binary.canonicalize()?;
    let java_home = java_binary
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| damaged("the Java folder is missing"))?;
    let lib_dir = java_home.join("lib");
    if !has_jvm_config(&lib_dir)? {
        return Err(damaged("lib/jvm.cfg is missing"));
    }

    let modules = lib_dir.join("modules");
    let security_config = if modules.exists() {
        check_modules(&modules)?;
        SECURITY_CONFIG
    } else {
        JAVA_8_SECURITY_CONFIG
    };
    if !has_content(&java_home.join(security_config)) {
        return Err(damaged(&format!("{security_config} is missing or empty")));
    }
    Ok(lib_dir)
}

fn has_content(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0)
}

fn has_jvm_config(lib_dir: &Path) -> Result<bool> {
    if lib_dir.join("jvm.cfg").is_file() {
        return Ok(true);
    }
    Ok(std::fs::read_dir(lib_dir)?
        .flatten()
        .any(|entry| entry.path().join("jvm.cfg").is_file()))
}

fn check_modules(path: &Path) -> Result<()> {
    let mut file = File::open(path)?;
    let actual = file.metadata()?.len();
    let expected = expected_modules_size(&mut file, actual)?;
    if actual < expected {
        return Err(damaged(&format!(
            "lib/modules has {actual} of {expected} bytes"
        )));
    }
    Ok(())
}

fn expected_modules_size(file: &mut File, actual: u64) -> Result<u64> {
    let mut header = [0u32; 7];
    for field in &mut header {
        *field = read_u32(file)?;
    }
    let [magic, version, _, _, table_length, locations_bytes, strings_bytes] = header;
    if magic != MODULES_MAGIC {
        return Err(damaged("lib/modules has no valid header"));
    }
    if version >> 16 != MODULES_MAJOR_VERSION {
        return Ok(0);
    }

    let tables_bytes = u64::from(table_length) * 8;
    let content_start =
        MODULES_HEADER_BYTES + tables_bytes + u64::from(locations_bytes) + u64::from(strings_bytes);
    if actual < content_start || content_start > MODULES_INDEX_LIMIT {
        return Err(damaged("lib/modules has no complete index"));
    }

    let mut index = vec![0; (tables_bytes + u64::from(locations_bytes)) as usize];
    file.read_exact(&mut index)?;
    let content_bytes = content_end(&index[tables_bytes as usize..])
        .ok_or_else(|| damaged("lib/modules has a broken index"))?;
    Ok(content_start.saturating_add(content_bytes))
}

fn content_end(mut locations: &[u8]) -> Option<u64> {
    let mut end = 0;
    let (mut offset, mut compressed, mut uncompressed) = (0u64, 0u64, 0u64);
    while let Some((&tag, rest)) = locations.split_first() {
        let kind = tag >> 3;
        if kind == 0 {
            let size = if compressed > 0 { compressed } else { uncompressed };
            end = end.max(offset.checked_add(size)?);
            (offset, compressed, uncompressed) = (0, 0, 0);
            locations = rest;
            continue;
        }

        let (bytes, rest) = rest.split_at_checked(usize::from(tag & 7) + 1)?;
        let value = bytes.iter().fold(0, |value, byte| value << 8 | u64::from(*byte));
        match kind {
            CONTENT_OFFSET => offset = value,
            COMPRESSED_SIZE => compressed = value,
            UNCOMPRESSED_SIZE => uncompressed = value,
            _ => {}
        }
        locations = rest;
    }
    Some(end)
}

fn read_u32(file: &mut File) -> Result<u32> {
    let mut bytes = [0; 4];
    file.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn damaged(message: &str) -> Error {
    Error::new(ErrorKind::InvalidData, message)
}
