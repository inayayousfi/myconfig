//! Files that belong to root, and the folders where programs look.
use std::{
    fs,
    path::{Path, PathBuf},
};

use xshell::cmd;

use crate::{System, SystemResult};

pub fn temporary_path(purpose: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    std::env::temp_dir().join(format!("inayos-{purpose}-{}-{nanos}", std::process::id()))
}

/// Extends PATH with `~/.local/bin` and Bun's global directory for agent tools.
pub fn agent_tool_path(system: &System) -> SystemResult<std::ffi::OsString> {
    let bun = system.home.join(".bun");
    Ok(std::env::join_paths(
        [system.home.join(".local/bin"), bun.join("bin")]
            .into_iter()
            .chain(std::env::split_paths(
                &system.shell.var_os("PATH").ok_or("PATH is unset")?,
            )),
    )?)
}

/// The folder that holds the user's configuration files, as KDE and GTK programs find it.
pub fn config_home(system: &System) -> PathBuf {
    system
        .shell
        .var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| system.home.join(".config"))
}

/// A root-owned file's contents, or `None` when it does not exist.
pub fn read_system_file(system: &System, path: &str) -> SystemResult<Option<String>> {
    read_system_bytes(system, path)?
        .map(|bytes| Ok(String::from_utf8(bytes)?))
        .transpose()
}

/// Reads a root-owned file that may hold binary data, or `None` when it is missing.
pub fn read_system_bytes(system: &System, path: &str) -> SystemResult<Option<Vec<u8>>> {
    if !system.succeeds(cmd!(system.shell, "sudo test -f {path}"))? {
        return Ok(None);
    }
    Ok(Some(
        system.read_bytes(cmd!(system.shell, "sudo cat {path}"))?,
    ))
}

/// Replaces a root-owned file with `sudo install`, without recording it. The callers
/// record the change themselves or undo a recorded one.
pub fn install_system_file(
    system: &System,
    path: &Path,
    contents: &[u8],
    mode: &str,
) -> SystemResult {
    let staged = temporary_path("system-file");
    fs::write(&staged, contents)?;
    let result = system.run(cmd!(system.shell, "sudo install -m {mode} {staged} {path}"));
    let cleanup = fs::remove_file(&staged);
    result?;
    Ok(cleanup?)
}
