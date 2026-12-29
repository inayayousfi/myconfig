//! The Proton versions that ProtonPlus keeps in Steam's folder, which the game launchers
//! share.
use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{System, SystemResult};

pub const STEAM: &str = ".local/share/Steam";
/// The files by which ProtonPlus recognizes Steam. Steam downloads them the first time it
/// starts.
pub const STEAM_MARKERS: [&str; 2] = ["steamclient.dll", "steamclient64.dll"];
/// Proton-GE's newest version, as ProtonPlus names its folder.
pub const LATEST: &str = "Proton-GE Latest";

pub fn proton(system: &System) -> PathBuf {
    system
        .home
        .join(STEAM)
        .join("compatibilitytools.d")
        .join(LATEST)
}

/// Creates the file `path`, and reports whether it was missing.
fn create_missing(path: &Path) -> SystemResult<bool> {
    match fs::File::create_new(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Runs `action` while ProtonPlus recognizes Steam, also before Steam's first start: the
/// marker files that are missing exist, empty, only while it runs.
pub fn with_steam_recognized(
    system: &System,
    action: impl FnOnce() -> SystemResult,
) -> SystemResult {
    let steam = system.home.join(STEAM);
    fs::create_dir_all(&steam)?;
    let mut created = Vec::new();
    let mut result = Ok(());
    for marker in STEAM_MARKERS {
        let path = steam.join(marker);
        match create_missing(&path) {
            Ok(true) => created.push(path),
            Ok(false) => {}
            Err(error) => {
                result = Err(error);
                break;
            }
        }
    }
    let result = result.and_then(|()| action());
    for path in created {
        fs::remove_file(path)?;
    }
    result
}
