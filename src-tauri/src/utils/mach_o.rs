use crate::utils::system_info::Architecture;
use std::fs::File;
use std::io::{ErrorKind, Read, Result};
use std::path::Path;

const THIN_64: [u8; 4] = [0xCF, 0xFA, 0xED, 0xFE];
const UNIVERSAL: [u8; 4] = [0xCA, 0xFE, 0xBA, 0xBE];
const UNIVERSAL_ENTRY_BYTES: usize = 20;
const MAX_UNIVERSAL_ENTRIES: usize = 16;
const CPU_X86_64: u32 = 0x0100_0007;
const CPU_ARM64: u32 = 0x0100_000C;

pub fn architectures(binary: &Path) -> Result<Vec<Architecture>> {
    let mut header = Vec::new();
    File::open(binary)?
        .take((8 + UNIVERSAL_ENTRY_BYTES * MAX_UNIVERSAL_ENTRIES) as u64)
        .read_to_end(&mut header)?;
    let Some((magic, rest)) = header.split_first_chunk::<4>() else {
        return Ok(Vec::new());
    };
    let Some((field, entries)) = rest.split_first_chunk::<4>() else {
        return Ok(Vec::new());
    };

    Ok(match *magic {
        THIN_64 => architecture(u32::from_le_bytes(*field)).into_iter().collect(),
        UNIVERSAL => entries
            .chunks_exact(UNIVERSAL_ENTRY_BYTES)
            .take(u32::from_be_bytes(*field) as usize)
            .filter_map(|entry| entry.first_chunk::<4>())
            .filter_map(|cpu| architecture(u32::from_be_bytes(*cpu)))
            .collect(),
        _ => Vec::new(),
    })
}

pub fn is_built_for(binary: &Path, wanted: Architecture) -> bool {
    match architectures(binary) {
        Ok(found) => found.is_empty() || found.contains(&wanted),
        Err(e) => e.kind() != ErrorKind::NotFound,
    }
}

fn architecture(cpu: u32) -> Option<Architecture> {
    match cpu {
        CPU_X86_64 => Some(Architecture::X64),
        CPU_ARM64 => Some(Architecture::AARCH64),
        _ => None,
    }
}
