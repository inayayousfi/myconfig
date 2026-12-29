//! Claude Code's own state file, changed under Claude's own lock.
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use inayos_system::claude::{with_half_pairs, without_half_pairs};
use serde_json::{Value, json};

use crate::Error;

/// How long another program may hold the lock.
const PATIENCE: Duration = Duration::from_secs(5);

/// The lock folder that Claude itself uses, deleted when this ends.
struct Lock(PathBuf);

impl Lock {
    fn take(state: &Path) -> Result<Self, Error> {
        let path = beside(state, ".lock");
        let started = Instant::now();
        loop {
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                    if started.elapsed() >= PATIENCE {
                        return Err(format!(
                            "Claude's state is busy: {}; try again",
                            path.display()
                        )
                        .into());
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                Err(error) => return Err(error.into()),
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Applies `change`, which returns whether it changed anything, and keeps the earlier state
/// as one backup.
pub fn edit(
    path: &Path,
    change: impl FnOnce(&mut Value) -> Result<bool, Error>,
) -> Result<(), Error> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let _lock = Lock::take(path)?;
    let earlier = match fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let mut state = match &earlier {
        Some(bytes) => serde_json::from_str(&without_half_pairs(std::str::from_utf8(bytes)?)?)
            .map_err(|error| format!("{} is not JSON: {error}", path.display()))?,
        None => json!({}),
    };
    if !change(&mut state)? {
        return Ok(());
    }
    if let Some(earlier) = &earlier {
        replace(&beside(path, ".before-inayos"), earlier)?;
    }
    let text = with_half_pairs(&serde_json::to_string_pretty(&state)?);
    replace(path, format!("{text}\n").as_bytes())
}

/// Replaces `path` in one step, so Claude never reads half of it. Only its owner reads it.
fn replace(path: &Path, contents: &[u8]) -> Result<(), Error> {
    let temporary = beside(path, &format!(".{}", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options
        .open(&temporary)
        .and_then(|mut file| {
            file.write_all(contents)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    Ok(written?)
}
