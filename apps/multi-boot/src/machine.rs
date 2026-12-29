//! The commands that read the systems, choose the next start and restart.
use std::{fs, path::Path, process::Command};

use crate::systems::{self, PREVIOUS_ENTRY, System, Target};

/// The entries that systemd-boot found at this start.
const LOADER_ENTRIES: &str =
    "/sys/firmware/efi/efivars/LoaderEntries-4a67b082-0a4c-41cf-b6c7-440b29bb8c4f";

/// Runs a command and returns its output, or what it said when it failed.
fn run(program: &str, arguments: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(arguments)
        .output()
        .map_err(|error| format!("{program} could not start: {error}"))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(format!("{program} failed: {}", said.trim()))
}

/// Whether the running system is the previous one, which runs on an overlay.
pub fn runs_previous() -> bool {
    fs::read_to_string("/proc/cmdline")
        .is_ok_and(|options| options.contains("systemd.volatile=overlay"))
}

/// The systems to choose from, the previous InayOS last.
pub fn systems() -> Result<Vec<System>, String> {
    let listing = run("efibootmgr", &[])?;
    let mut systems = systems::firmware(&listing, |guid| {
        Path::new("/dev/disk/by-partuuid")
            .join(guid.to_ascii_lowercase())
            .exists()
    });
    if !runs_previous() && fs::read(LOADER_ENTRIES).is_ok_and(|bytes| systems::has_previous(&bytes))
    {
        systems.push(System {
            target: Target::Previous,
            name: "Previous InayOS".to_owned(),
        });
    }
    Ok(systems)
}

/// Makes `target` the next start, once. It needs root, and accepts only a system that
/// `systems` offers, because any user of the desktop may ask for it.
pub fn choose(target: &Target) -> Result<(), String> {
    if !systems()?.iter().any(|system| system.target == *target) {
        return Err(format!("{target} is not a system of this computer"));
    }
    match target {
        Target::Firmware(number) => run("efibootmgr", &["--quiet", "--bootnext", number]),
        Target::Previous => run("bootctl", &["set-oneshot", PREVIOUS_ENTRY]),
    }
    .map(drop)
}

/// Makes `target` the next start with root's rights, then restarts. Plasma closes the
/// applications first, so each one can ask to save.
pub fn restart_into(target: &Target) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let program = program.to_str().ok_or("the program's path is not UTF-8")?;
    run("pkexec", &[program, "choose", &target.to_string()])?;
    run(
        "busctl",
        &[
            "--user",
            "call",
            "org.kde.Shutdown",
            "/Shutdown",
            "org.kde.Shutdown",
            "logoutAndReboot",
        ],
    )
    .or_else(|_| run("systemctl", &["reboot"]))
    .map(drop)
}
