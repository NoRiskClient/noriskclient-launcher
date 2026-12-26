use crate::utils::mach_o;
use crate::utils::system_info::Architecture;
use std::os::unix::process::CommandExt;
use std::process::Command;

pub fn restart_natively() {
    if !is_translated() {
        return;
    }
    let Ok(launcher) = std::env::current_exe() else {
        return;
    };
    let carries_native_code = mach_o::architectures(&launcher)
        .is_ok_and(|found| found.contains(&Architecture::AARCH64));
    if !carries_native_code {
        return;
    }

    let error = Command::new("/usr/bin/arch")
        .arg("-arm64")
        .arg(launcher)
        .args(std::env::args_os().skip(1))
        .exec();
    eprintln!("Could not leave Rosetta: {error}");
}

fn is_translated() -> bool {
    let mut translated: libc::c_int = 0;
    let mut size = std::mem::size_of::<libc::c_int>();
    let result = unsafe {
        libc::sysctlbyname(
            c"sysctl.proc_translated".as_ptr(),
            (&mut translated as *mut libc::c_int).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    result == 0 && translated == 1
}
