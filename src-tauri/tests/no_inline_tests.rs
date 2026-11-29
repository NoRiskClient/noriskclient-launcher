use std::fs;
use std::path::{Path, PathBuf};

const MARKERS: [&str; 3] = ["#[cfg(test)]", "#[test]", "#[tokio::test]"];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

fn source_roots(manifest: &Path) -> Vec<PathBuf> {
    let mut roots = vec![manifest.join("src")];
    if let Ok(crates) = fs::read_dir(manifest.join("crates")) {
        roots.extend(crates.flatten().map(|entry| entry.path().join("src")));
    }
    roots
}

#[test]
fn no_source_file_contains_inline_tests() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for root in source_roots(manifest) {
        rust_files(&root, &mut files);
    }
    assert!(files.len() > 100, "found only {} source files", files.len());

    let mut found = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        for (index, line) in text.lines().enumerate() {
            if MARKERS.iter().any(|marker| line.contains(marker)) {
                let shown = file.strip_prefix(manifest).unwrap_or(&file).display();
                found.push(format!("{shown}:{}: {}", index + 1, line.trim()));
            }
        }
    }

    assert!(
        found.is_empty(),
        "inline tests belong in a tests folder:\n{}",
        found.join("\n")
    );
}
