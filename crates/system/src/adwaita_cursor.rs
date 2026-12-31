//! The GNOME Adwaita SVG cursor theme, built from the latest stable GNOME Shell release.
//!
//! GNOME 51+ ships Adwaita's SVG cursors in `gnome-shell`'s `data/cursor-theme` tree in
//! the `cursors_scalable/` format that KDE Plasma reads directly, but compiles them into a
//! GResource instead of installing them under `/usr/share/icons`. This module fetches that
//! folder, adds KDE and X11 alias links, and runs `kcursorgen` to generate the XCursor
//! fallback that `plasma-apply-cursortheme` and XWayland/GTK programs require.
use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use xshell::cmd;

use crate::{System, SystemResult, remove_user_path, symlink};

pub const THEME: &str = "Adwaita-Scalable";
pub const SIZE: &str = "24";

const SCALES: &str = "1,1.25,1.5,2,3";
const TAGS_URL: &str = "https://gitlab.gnome.org/api/v4/projects/GNOME%2Fgnome-shell/repository/tags?order_by=version&sort=desc&per_page=20";
const INDEX_THEME: &str = "[Icon Theme]\nName=Adwaita\nComment=GNOME Adwaita SVG cursors\n";

/// X11, GTK and KDE cursor names mapped to the CSS cursor-shape names that GNOME Shell
/// ships in `cursors_scalable/`.
const ALIASES: &[(&str, &str)] = &[
    ("arrow", "default"),
    ("left_ptr", "default"),
    ("top_left_arrow", "default"),
    ("wayland-cursor", "default"),
    ("dnd-move", "default"),
    ("dnd-none", "default"),
    ("dnd-copy", "copy"),
    ("dnd-no-drop", "no-drop"),
    ("hand1", "grab"),
    ("openhand", "grab"),
    ("closedhand", "grabbing"),
    ("hand2", "pointer"),
    ("pointing_hand", "pointer"),
    ("xterm", "text"),
    ("ibeam", "text"),
    ("watch", "wait"),
    ("half-busy", "progress"),
    ("left_ptr_watch", "progress"),
    ("question_arrow", "help"),
    ("left_ptr_help", "help"),
    ("whats_this", "help"),
    ("fleur", "all-resize"),
    ("size_all", "all-resize"),
    ("cross", "crosshair"),
    ("cross_reverse", "crosshair"),
    ("diamond_cross", "crosshair"),
    ("tcross", "crosshair"),
    ("forbidden", "not-allowed"),
    ("crossed_circle", "not-allowed"),
    ("circle", "not-allowed"),
    ("link", "alias"),
    ("split_h", "col-resize"),
    ("split_v", "row-resize"),
    ("sb_h_double_arrow", "ew-resize"),
    ("h_double_arrow", "ew-resize"),
    ("size_hor", "ew-resize"),
    ("size-hor", "ew-resize"),
    ("sb_v_double_arrow", "ns-resize"),
    ("v_double_arrow", "ns-resize"),
    ("size_ver", "ns-resize"),
    ("size-ver", "ns-resize"),
    ("bd_double_arrow", "nwse-resize"),
    ("size_fdiag", "nwse-resize"),
    ("size-fdiag", "nwse-resize"),
    ("fd_double_arrow", "nesw-resize"),
    ("size_bdiag", "nesw-resize"),
    ("size-bdiag", "nesw-resize"),
    ("bottom_left_corner", "sw-resize"),
    ("bottom_right_corner", "se-resize"),
    ("bottom_side", "s-resize"),
    ("left_side", "w-resize"),
    ("right_side", "e-resize"),
    ("top_left_corner", "nw-resize"),
    ("top_right_corner", "ne-resize"),
    ("top_side", "n-resize"),
    ("x-cursor", "X_cursor"),
];

pub fn theme_directory(home: &Path) -> PathBuf {
    home.join(".local/share/icons").join(THEME)
}

/// `plasma-apply-cursortheme` discovers user themes under `~/.icons` rather than
/// `~/.local/share/icons`, so this link points back to `theme_directory`.
pub fn icons_link(home: &Path) -> PathBuf {
    home.join(".icons").join(THEME)
}

pub fn icons_link_target() -> PathBuf {
    PathBuf::from(format!("../.local/share/icons/{THEME}"))
}

pub fn version_file(home: &Path) -> PathBuf {
    theme_directory(home).join("version")
}

pub fn installed_version(home: &Path) -> Option<String> {
    let text = fs::read_to_string(version_file(home)).ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

pub fn is_complete(theme: &Path) -> bool {
    theme.join("index.theme").is_file()
        && theme.join("version").is_file()
        && theme.join("cursors_scalable/default/default.svg").is_file()
        && theme.join("cursors/default").exists()
}

#[derive(Deserialize)]
struct Tag {
    name: String,
}

fn parse_stable_version(name: &str) -> Option<Vec<u32>> {
    let parts: Option<Vec<u32>> = name
        .split('.')
        .map(|part| {
            (!part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| part.parse::<u32>().ok())
                .flatten()
        })
        .collect();
    let parts = parts?;
    (parts.len() >= 2).then_some(parts)
}

/// Picks the highest numeric stable tag (such as `51.2`, skipping `51.beta` or `51.rc`)
/// from the JSON array that GitLab's tags API returns.
pub fn pick_latest_stable_tag(json: &str) -> SystemResult<String> {
    let tags: Vec<Tag> = serde_json::from_str(json)
        .map_err(|error| format!("could not parse GNOME Shell tags: {error}"))?;
    tags.into_iter()
        .filter_map(|tag| parse_stable_version(&tag.name).map(|parsed| (parsed, tag.name)))
        .max_by(|(left, _), (right, _)| left.cmp(right))
        .map(|(_, name)| name)
        .ok_or_else(|| "no stable GNOME Shell release tag found".into())
}

pub fn latest_version(system: &System) -> SystemResult<String> {
    let json = system.read(cmd!(system.shell, "curl -fsSL {TAGS_URL}"))?;
    pick_latest_stable_tag(&json)
}

/// Installs the latest stable GNOME Shell Adwaita SVG cursors into `theme_directory`,
/// skipping the download when that version is already installed and complete. Returns the
/// version that was installed, or `None` when nothing changed.
pub fn install_latest(system: &System) -> SystemResult<Option<String>> {
    let version = latest_version(system)?;
    let target = theme_directory(system.home);
    if installed_version(system.home).as_deref() == Some(version.as_str()) && is_complete(&target) {
        return Ok(None);
    }
    install_version(system, &version)?;
    Ok(Some(version))
}

struct StagingGuard(PathBuf);

impl Drop for StagingGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn find_cursors_scalable(root: &Path, depth: usize) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() == "cursors_scalable" {
                return Some(path);
            }
            if let Some(found) = find_cursors_scalable(&path, depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

fn add_aliases(scalable: &Path) -> SystemResult {
    for (alias, target) in ALIASES {
        let target_path = scalable.join(target);
        let alias_path = scalable.join(alias);
        if target_path.exists() && fs::symlink_metadata(&alias_path).is_err() {
            symlink(Path::new(target), &alias_path)?;
        }
    }
    Ok(())
}

fn replace_directory(staging: &Path, target: &Path) -> SystemResult {
    if fs::symlink_metadata(target).is_err() {
        fs::rename(staging, target)?;
        return Ok(());
    }
    let parent = target.parent().ok_or("theme directory has no parent")?;
    let backup = parent.join(format!(".{THEME}-backup-{}", std::process::id()));
    remove_user_path(&backup)?;
    fs::rename(target, &backup)?;
    if let Err(error) = fs::rename(staging, target) {
        let _ = fs::rename(&backup, target);
        return Err(error.into());
    }
    let _ = fs::remove_dir_all(&backup);
    Ok(())
}

fn install_version(system: &System, version: &str) -> SystemResult {
    let sh = system.shell;
    let target = theme_directory(system.home);
    let icons_root = target.parent().ok_or("theme directory has no parent")?;
    fs::create_dir_all(icons_root)?;

    let work_root = icons_root.join(format!(".{THEME}-staging-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work_root);
    fs::create_dir_all(&work_root)?;
    let _guard = StagingGuard(work_root.clone());

    let archive = work_root.join("cursors.tar.gz");
    let extracted = work_root.join("extracted");
    let staged_theme = work_root.join("theme");
    fs::create_dir_all(&extracted)?;
    fs::create_dir_all(&staged_theme)?;

    let url = format!(
        "https://gitlab.gnome.org/GNOME/gnome-shell/-/archive/{version}/gnome-shell-{version}.tar.gz?path=data/cursor-theme"
    );
    system.run(cmd!(sh, "curl -fsSL {url} -o {archive}"))?;
    system.run(cmd!(sh, "tar -xzf {archive} -C {extracted}"))?;

    let source_scalable = find_cursors_scalable(&extracted, 8)
        .ok_or_else(|| format!("GNOME Shell {version} archive holds no cursors_scalable folder"))?;
    let scalable = staged_theme.join("cursors_scalable");
    fs::rename(&source_scalable, &scalable)?;
    add_aliases(&scalable)?;

    let cursors = staged_theme.join("cursors");
    fs::create_dir_all(&cursors)?;
    system.read(
        cmd!(
            sh,
            "kcursorgen --svg-theme-to-xcursor --svg-dir {scalable} --xcursor-dir {cursors} --sizes {SIZE} --scales {SCALES}"
        )
        .env("QT_QPA_PLATFORM", "offscreen")
        .env("QT_LOGGING_RULES", "qt.svg.warning=false"),
    )?;

    fs::write(staged_theme.join("index.theme"), INDEX_THEME)?;
    fs::write(staged_theme.join("version"), format!("{version}\n"))?;

    if !is_complete(&staged_theme) {
        return Err(format!("Adwaita SVG cursor theme for {version} is incomplete").into());
    }

    replace_directory(&staged_theme, &target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_highest_stable_version_and_skips_prereleases() {
        let json = r#"[
            {"name": "52.alpha"},
            {"name": "50.7"},
            {"name": "51.beta"},
            {"name": "51.2"},
            {"name": "51.10"},
            {"name": "51.rc"}
        ]"#;
        assert_eq!(pick_latest_stable_tag(json).unwrap(), "51.10");
    }

    #[test]
    fn rejects_list_with_only_prereleases() {
        let json = r#"[{"name": "52.alpha"}, {"name": "52.beta"}]"#;
        assert!(pick_latest_stable_tag(json).is_err());
    }
}
