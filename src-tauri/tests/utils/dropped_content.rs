use noriskclient_launcher_v3_lib::utils::dropped_content::{copy_schematics, detect, DroppedKind};
use std::io::Write;
use std::path::{Path, PathBuf};

fn write_zip(folder: &Path, name: &str, entries: &[&str]) -> PathBuf {
    let path = folder.join(name);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for entry in entries {
        zip.start_file(*entry, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"{}").unwrap();
    }
    zip.finish().unwrap();
    path
}

async fn detect_zip(entries: &[&str]) -> DroppedKind {
    let folder = tempfile::tempdir().unwrap();
    detect(&write_zip(folder.path(), "Some.ZIP", entries)).await
}

#[tokio::test]
async fn tells_archives_apart_by_their_content() {
    use DroppedKind::*;
    let cases: [(&[&str], DroppedKind); 15] = [
        (&["pack.mcmeta", "assets/minecraft/a.png"], ResourcePack),
        (&["pack.mcmeta", "data/minecraft/a.json"], DataPack),
        (&["pack.mcmeta", "assets/a/b", "data/a/b"], ResourceAndDataPack),
        (&["shaders/final.fsh"], ShaderPack),
        (&["Pack v1/shaders/final.fsh"], ShaderPack),
        (&["manifest.json", "overrides/shaders/a.fsh"], Modpack),
        (&["modrinth.index.json"], Modpack),
        (&["Castle/level.dat", "Castle/region/r.0.0.mca"], World),
        (&["level.dat", "shaders/final.fsh"], World),
        (&["manifest.json", "overrides/saves/Castle/level.dat"], Modpack),
        (&["fabric.mod.json", "a/Mod.class"], Mod),
        (&["META-INF/mods.toml", "pack.mcmeta", "assets/a/b"], Mod),
        (&["mcmod.info", "a/Mod.class"], Mod),
        (&["modrinth.index.json", "overrides/fabric.mod.json"], Modpack),
        (&["readme.txt", "docs/shaders"], Unknown),
    ];
    for (entries, expected) in cases {
        assert_eq!(detect_zip(entries).await, expected, "{entries:?}");
    }
}

#[tokio::test]
async fn tells_files_and_folders_apart() {
    let folder = tempfile::tempdir().unwrap();
    let world = folder.path().join("My World v1.2");
    std::fs::create_dir(&world).unwrap();
    assert_eq!(detect(&world).await, DroppedKind::Unknown);
    std::fs::write(world.join("level.dat"), b"").unwrap();
    assert_eq!(detect(&world).await, DroppedKind::World);

    for (name, expected) in [
        ("sodium.jar", DroppedKind::Mod),
        ("sodium.jar.disabled", DroppedKind::Mod),
        ("pack.mrpack", DroppedKind::Modpack),
        ("house.Litematic", DroppedKind::Schematic),
        ("house.schem", DroppedKind::Schematic),
        ("broken.zip", DroppedKind::Unknown),
        ("notes.txt", DroppedKind::Unknown),
    ] {
        let path = folder.path().join(name);
        std::fs::write(&path, b"text").unwrap();
        assert_eq!(detect(&path).await, expected, "{name}");
    }
}

#[tokio::test]
async fn puts_schematics_where_their_mod_looks_for_them() {
    let folder = tempfile::tempdir().unwrap();
    let instance = folder.path().join("instance");
    let sources = ["a.litematic", "b.schem"].map(|name| folder.path().join(name));
    for source in &sources {
        std::fs::write(source, b"new").unwrap();
    }

    copy_schematics(&instance, &sources).await.unwrap();

    assert!(instance.join("schematics/a.litematic").is_file());
    assert!(instance.join("config/worldedit/schematics/b.schem").is_file());
    assert!(copy_schematics(&instance, &sources).await.is_err());
}
