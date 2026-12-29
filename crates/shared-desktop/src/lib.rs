//! Moves items between Windows' shared desktops, Public and Default, and your own desktop.
//! `inayos-windows-setup` and `inayos-windows-update` both move them.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

use inayos_system::{Snapshot, System, SystemResult, powershell};
use serde::{Deserialize, Serialize};

/// An item moved from a shared desktop, and what the item of the same name on your desktop
/// held before.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Moved {
    pub from: PathBuf,
    pub to: PathBuf,
    pub replaced: Snapshot,
}

/// Your Desktop folder as Windows reports it, which OneDrive can move out of the profile.
pub fn user_desktop(system: &System) -> SystemResult<PathBuf> {
    let desktop = powershell(system, "[Environment]::GetFolderPath('Desktop')")?;
    if desktop.is_empty() {
        return Err("Windows did not report a Desktop folder".into());
    }
    Ok(PathBuf::from(desktop))
}

pub fn shared_desktops() -> SystemResult<Vec<PathBuf>> {
    let var = |name: &str| std::env::var_os(name).ok_or_else(|| format!("{name} is unset"));
    let system_drive = var("SystemDrive")?;
    Ok(vec![
        PathBuf::from(var("PUBLIC")?).join("Desktop"),
        PathBuf::from(format!(
            "{}\\Users\\Default\\Desktop",
            system_drive.to_string_lossy()
        )),
    ])
}

fn remove_item(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn copy_item(source: &Path, target: &Path) -> SystemResult {
    Snapshot::capture(source)?.restore(target)
}

/// Moves one item, keeping the replaced target until the move succeeded.
fn move_item(source: &Path, target: &Path, replace: bool) -> SystemResult {
    let pending = if replace {
        let mut path = PathBuf::from(format!(
            "{}.inayos-pending-{}",
            target.display(),
            std::process::id()
        ));
        let mut suffix = 1;
        while fs::symlink_metadata(&path).is_ok() {
            path = format!("{}.{suffix}", path.display()).into();
            suffix += 1;
        }
        fs::rename(target, &path)?;
        Some(path)
    } else {
        None
    };
    let moved = match fs::rename(source, target) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            copy_item(source, target).and_then(|()| Ok(remove_item(source)?))
        }
        Err(error) => Err(error.into()),
    };
    if let Err(error) = moved {
        if fs::symlink_metadata(target).is_ok() {
            remove_item(target)?;
        }
        if let Some(previous) = pending {
            fs::rename(previous, target)?;
        }
        return Err(error);
    }
    if let Some(previous) = pending {
        remove_item(&previous)?;
    }
    Ok(())
}

/// Each shared desktop item, as its path and its path on `desktop`.
pub fn shared_items(desktop: &Path) -> SystemResult<Vec<(PathBuf, PathBuf)>> {
    let mut items = Vec::new();
    for source in shared_desktops()?.iter().filter(|source| source.is_dir()) {
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            let name = entry.file_name();
            if !name.to_string_lossy().eq_ignore_ascii_case("desktop.ini") {
                items.push((entry.path(), desktop.join(&name)));
            }
        }
    }
    Ok(items)
}

/// Moves every shared item onto `desktop`. An item already there is replaced only when
/// its shared item is in `replace`, and kept otherwise. Each move is passed to `moved` as
/// soon as it happens; an item that fails is listed in the returned error after the
/// others were tried.
pub fn move_items(
    desktop: &Path,
    replace: &[PathBuf],
    moved: &mut dyn FnMut(Moved) -> SystemResult,
) -> SystemResult {
    let mut failures = Vec::new();
    for (from, to) in shared_items(desktop)? {
        let replaced = Snapshot::capture(&to)?;
        let replacing = replaced != Snapshot::Missing;
        if replacing && !replace.contains(&from) {
            continue;
        }
        match move_item(&from, &to, replacing) {
            Ok(()) => moved(Moved { from, to, replaced })?,
            Err(error) => failures.push(format!("{}: {error}", from.display())),
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!("could not move {}", failures.join("; ")).into())
    }
}

pub fn move_back(from: &Path, to: &Path, replaced: &Snapshot) -> SystemResult {
    if fs::symlink_metadata(to).is_ok() {
        if fs::symlink_metadata(from).is_ok() {
            return Err(format!("{} already exists", from.display()).into());
        }
        move_item(to, from, false)?;
    }
    replaced.restore(to)
}

/// Moves the shared items onto `desktop`, replacing only the
/// items that the JSON list in `replace` names, and rewrites `record` after each move so
/// a failure still leaves the list of moves made.
pub fn move_listed(record: &Path, desktop: &Path, replace: &Path) -> SystemResult {
    let replace: Vec<PathBuf> = serde_json::from_slice(&fs::read(replace)?)?;
    let mut changes = Vec::new();
    let mut moved = |change: Moved| -> SystemResult {
        changes.push(change);
        fs::write(record, serde_json::to_vec(&changes)?)?;
        Ok(())
    };
    fs::write(record, b"[]")?;
    move_items(desktop, &replace, &mut moved)
}

/// Undoes the one move that the file `change` describes.
pub fn move_back_described(change: &Path) -> SystemResult {
    let Moved { from, to, replaced } = serde_json::from_slice(&fs::read(change)?)?;
    move_back(&from, &to, &replaced)
}
