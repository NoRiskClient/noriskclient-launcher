#![cfg(target_os = "linux")]

use noriskclient_launcher_v3_lib::utils::webkit_gpu_linux::{can_force_gpu, nvidia_driver_branch};

fn drivers(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[test]
fn reads_the_branch_of_open_and_proprietary_drivers() {
    let open = "NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  615.71.09  Release Build  (dvs-builder)\nGCC version:  gcc version 13.3.0\n";
    let proprietary = "NVRM version: NVIDIA UNIX x86_64 Kernel Module  580.178.04  Tue Sep  1 2026\n";
    assert_eq!(nvidia_driver_branch(open), Some(615));
    assert_eq!(nvidia_driver_branch(proprietary), Some(580));
    assert_eq!(nvidia_driver_branch("GCC version:  gcc version 13.3.0\n"), None);
}

#[test]
fn forces_the_gpu_only_where_it_is_safe() {
    assert!(can_force_gpu(615, false, &drivers(&["nvidia"])));
    assert!(!can_force_gpu(580, false, &drivers(&["nvidia"])));
    assert!(!can_force_gpu(615, true, &drivers(&["nvidia"])));
    assert!(!can_force_gpu(615, false, &drivers(&["i915", "nvidia"])));
}
