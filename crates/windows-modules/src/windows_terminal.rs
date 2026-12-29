//! Windows Terminal settings.
use std::path::{Path, PathBuf};

use embedded_dotfiles::WINDOWS_ASSETS;
use serde_json::Value;

use inayos_modules::{Context, Footprint, Module, ModuleResult, Need, Package};

pub struct WindowsTerminal;

fn settings_path(ctx: &Context) -> ModuleResult<PathBuf> {
    let local = ctx
        .shell
        .var_os("LOCALAPPDATA")
        .ok_or("LOCALAPPDATA is unset")?;
    Ok(Path::new(&local)
        .join("Packages/Microsoft.WindowsTerminal_8wekyb3d8bbwe/LocalState/settings.json"))
}

fn contents() -> &'static [u8] {
    WINDOWS_ASSETS
        .dotfiles
        .WindowsTerminal
        .settings_json
        .content
}

/// Whether `live`, the content of the settings file, holds every setting of the repository.
///
/// Windows Terminal rewrites this file by itself: it changes the layout, reorders the key
/// bindings, and adds a profile for each WSL distribution it finds. So the bytes say nothing,
/// and a setting that only the live file has is accepted.
fn is_current(live: &[u8]) -> ModuleResult<bool> {
    let wanted: Value = serde_json::from_slice(contents())?;
    Ok(serde_json::from_slice(live).is_ok_and(|live| holds(&live, &wanted)))
}

/// Whether `live` has every value of `wanted`, in any order.
fn holds(live: &Value, wanted: &Value) -> bool {
    match (live, wanted) {
        (Value::Object(live), Value::Object(wanted)) => wanted
            .iter()
            .all(|(key, value)| live.get(key).is_some_and(|live| holds(live, value))),
        (Value::Array(live), Value::Array(wanted)) => wanted
            .iter()
            .all(|value| live.iter().any(|live| holds(live, value))),
        _ => live == wanted,
    }
}

impl Module for WindowsTerminal {
    fn name(&self) -> &'static str {
        "windows-terminal"
    }

    fn needs(&self) -> &'static [Need] {
        &[]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint {
            packages: vec![Package::WindowsTerminal],
            settings: Vec::new(),
        }
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        let path = settings_path(ctx)?;
        if std::fs::symlink_metadata(&path)
            .is_ok_and(|metadata| !metadata.is_file() || metadata.file_type().is_symlink())
        {
            return Err(format!(
                "Windows Terminal settings are not a regular file: {}",
                path.display()
            )
            .into());
        }
        if path.exists() && is_current(&std::fs::read(&path)?)? {
            return Ok(());
        }
        ctx.write_file(&path, contents(), false)
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        let path = settings_path(ctx)?;
        if !is_current(&std::fs::read(&path)?)? {
            return Err(format!("{} lacks settings of the repository", path.display()).into());
        }
        Ok(())
    }

    fn remove(&self, _ctx: &Context) -> ModuleResult {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// What Windows Terminal made of the file on a guest with Arch WSL: another layout, the
    /// key bindings in another order, and a profile for the distribution.
    fn rewritten() -> Value {
        let mut live: Value = serde_json::from_slice(contents()).unwrap();
        live["keybindings"].as_array_mut().unwrap().swap(0, 2);
        live["profiles"]["list"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "guid": "{b1db9fec-512b-5785-a0b9-71ffad0dc6ad}",
                "hidden": false,
                "name": "vcu--subsystem",
                "source": "Microsoft.WSL"
            }));
        live
    }

    fn is_current_as(live: &Value) -> bool {
        is_current(&serde_json::to_vec_pretty(live).unwrap()).unwrap()
    }

    #[test]
    fn the_settings_stay_current_after_windows_terminal_rewrites_them() {
        assert!(is_current_as(&rewritten()));
    }

    #[test]
    fn a_changed_or_missing_setting_is_not_current() {
        let mut live = rewritten();
        live["profiles"]["defaults"]["font"]["size"] = json!(12);
        assert!(!is_current_as(&live));

        let mut live = rewritten();
        live["keybindings"].as_array_mut().unwrap().remove(1);
        assert!(!is_current_as(&live));
    }
}
