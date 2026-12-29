use crate::minecraft::dto::forge_meta::ForgeVersion;
use log::info;
use std::path::PathBuf;

const MAIN_CLASS_WITHOUT_JVM_ARGUMENTS: &str = "net.minecraftforge.bootstrap.ForgeBootstrap";
const CLASSPATH_COPY: &str = "-DlegacyClassPath=${classpath}";
const IGNORE_LIST_PROPERTY: &str = "-DignoreList=";
const LIBRARY_DIRECTORY_PROPERTY: &str = "-DlibraryDirectory=";

pub struct ForgeArguments;

fn ignore_minecraft_jar(argument: &str) -> String {
    if argument.starts_with(IGNORE_LIST_PROPERTY) && !argument.contains("${version_name}") {
        format!("{argument},${{version_name}}.jar")
    } else {
        argument.to_string()
    }
}

impl ForgeArguments {
    pub fn get_game_arguments(forge_version: &ForgeVersion) -> Vec<String> {
        if let Some(args) = &forge_version.arguments {
            args.game.clone()
        } else {
            Vec::new()
        }
    }

    pub fn get_jvm_arguments(
        forge_version: &ForgeVersion,
        library_directory: &PathBuf,
        version_name: &str,
    ) -> Vec<String> {
        if let Some(args) = &forge_version.arguments {
            let classpath_separator = if cfg!(windows) { ";" } else { ":" };
            let library_dir = library_directory.to_string_lossy().replace("\\", "/");

            info!("=== Forge JVM Arguments Debug ===");
            info!("Library Directory: {}", library_dir);
            info!("Classpath Separator: {}", classpath_separator);
            info!("Version Name: {}", version_name);

            let mut jvm_args: Vec<String> = args
                .jvm
                .iter()
                .filter(|arg| *arg != CLASSPATH_COPY)
                .map(|arg| {
                    info!("Original argument: {}", arg);
                    let replaced = ignore_minecraft_jar(arg)
                        .replace("${library_directory}", &library_dir)
                        .replace("${classpath_separator}", classpath_separator)
                        .replace("${version_name}", version_name);
                    info!("Replaced argument: {}", replaced);
                    replaced
                })
                .collect();
            if forge_version.main_class == MAIN_CLASS_WITHOUT_JVM_ARGUMENTS
                && !jvm_args
                    .iter()
                    .any(|arg| arg.starts_with(LIBRARY_DIRECTORY_PROPERTY))
            {
                jvm_args.push(format!("{LIBRARY_DIRECTORY_PROPERTY}{library_dir}"));
            }
            jvm_args
        } else {
            Vec::new()
        }
    }
}
