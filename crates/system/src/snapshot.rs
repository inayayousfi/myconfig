//! What a path held, kept so that it can be put back.
use std::{
    fs,
    path::{Path, PathBuf},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};

use crate::SystemResult;

/// What a path held before a program changed it. `state.json` stores it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Snapshot {
    Missing,
    File {
        /// Base64 of the file contents.
        contents: String,
        executable: bool,
    },
    Link {
        target: PathBuf,
    },
    Directory {
        entries: Vec<(String, Snapshot)>,
    },
}

impl Snapshot {
    pub fn file(contents: &[u8], executable: bool) -> Self {
        Self::File {
            contents: STANDARD.encode(contents),
            executable,
        }
    }

    pub fn contents(encoded: &str) -> SystemResult<Vec<u8>> {
        Ok(STANDARD.decode(encoded)?)
    }

    /// Reads a path owned by the current user, following nothing.
    pub fn capture(path: &Path) -> SystemResult<Self> {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Self::Missing),
            Err(error) => return Err(error.into()),
        };
        if metadata.file_type().is_symlink() {
            return Ok(Self::Link {
                target: fs::read_link(path)?,
            });
        }
        if metadata.is_dir() {
            let mut entries = Vec::new();
            for entry in fs::read_dir(path)? {
                let entry = entry?;
                let name = entry
                    .file_name()
                    .into_string()
                    .map_err(|name| format!("file name is not UTF-8: {name:?}"))?;
                entries.push((name, Self::capture(&entry.path())?));
            }
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            return Ok(Self::Directory { entries });
        }
        Ok(Self::file(&fs::read(path)?, is_executable(&metadata)))
    }

    /// Puts a captured path back. The path must not exist.
    pub fn restore(&self, path: &Path) -> SystemResult {
        match self {
            Self::Missing => {}
            Self::File {
                contents,
                executable,
            } => {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(path, Self::contents(contents)?)?;
                set_executable(path, *executable)?;
            }
            Self::Link { target } => {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                symlink(target, path)?;
            }
            Self::Directory { entries } => {
                fs::create_dir_all(path)?;
                for (name, entry) in entries {
                    entry.restore(&path.join(name))?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(unix)]
fn is_executable(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_metadata: &fs::Metadata) -> bool {
    false
}

#[cfg(unix)]
pub fn set_executable(path: &Path, executable: bool) -> SystemResult {
    use std::os::unix::fs::PermissionsExt;
    if executable {
        let mut permissions = fs::metadata(path)?.permissions();
        permissions.set_mode(permissions.mode() | 0o111);
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

#[cfg(not(unix))]
pub fn set_executable(_path: &Path, _executable: bool) -> SystemResult {
    Ok(())
}

#[cfg(unix)]
pub fn symlink(target: &Path, path: &Path) -> SystemResult {
    std::os::unix::fs::symlink(target, path)?;
    Ok(())
}

#[cfg(windows)]
pub fn symlink(target: &Path, path: &Path) -> SystemResult {
    let resolved = path.parent().map(|parent| parent.join(target));
    if resolved.is_some_and(|resolved| resolved.is_dir()) {
        std::os::windows::fs::symlink_dir(target, path)?;
    } else {
        std::os::windows::fs::symlink_file(target, path)?;
    }
    Ok(())
}

/// Deletes the file, link or folder at `path`, when there is one.
pub fn remove_user_path(path: &Path) -> SystemResult {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path)?,
        Ok(_) => fs::remove_file(path)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}
