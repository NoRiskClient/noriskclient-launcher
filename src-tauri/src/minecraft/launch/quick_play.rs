use crate::minecraft::dto::piston_meta::{Arguments, PistonMeta};
use crate::utils::mc_utils::resolve_join_address;
use log::{info, warn};
use std::ops::Range;

const RELEASED_WITH_JOIN_CRASH: Range<&str> = "2018-10-24".."2022-07-27";

pub async fn quick_play_arguments(
    piston_meta: &PistonMeta,
    world: Option<&str>,
    server: Option<&str>,
    own_arguments: &[String],
) -> Vec<String> {
    let supported = piston_meta.arguments.as_ref().is_some_and(Arguments::supports_quick_play);
    match (world, server) {
        (Some(world), _) if supported => arguments_for("--quickPlaySingleplayer", world),
        (Some(world), _) => {
            warn!("Minecraft {} cannot open a world on start: {}", piston_meta.id, world);
            Vec::new()
        }
        (None, Some(server)) if supported => arguments_for("--quickPlayMultiplayer", server),
        (None, Some(_)) if joins_before_resources_are_loaded(piston_meta) => {
            warn!("Minecraft {} can crash when it joins a server on start, not joining", piston_meta.id);
            Vec::new()
        }
        (None, Some(_)) if own_arguments.iter().any(|argument| argument == "--server") => {
            warn!("The profile already has a --server argument, Minecraft accepts only one");
            Vec::new()
        }
        (None, Some(server)) => join_arguments(server).await,
        (None, None) => Vec::new(),
    }
}

fn joins_before_resources_are_loaded(piston_meta: &PistonMeta) -> bool {
    RELEASED_WITH_JOIN_CRASH.contains(&piston_meta.release_time.as_str())
}

fn arguments_for(name: &str, value: &str) -> Vec<String> {
    info!("Adding {} argument: {}", name, value);
    vec![name.to_string(), value.to_string()]
}

async fn join_arguments(server: &str) -> Vec<String> {
    match resolve_join_address(server).await {
        Ok((host, port)) => {
            info!("Adding --server and --port arguments: {} {}", host, port);
            vec!["--server".to_string(), host, "--port".to_string(), port.to_string()]
        }
        Err(e) => {
            warn!("Cannot join '{}' on start: {}", server, e);
            Vec::new()
        }
    }
}
