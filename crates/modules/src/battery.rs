//! The battery of a laptop: a charge limit that makes it last more years, notifications that
//! repeat while it is low, and a clean power-off before it is empty.
//!
//! The UPower configuration and the user unit are under `dotfiles/assets/battery`, installed
//! at the same path under `/`.
use std::path::{Path, PathBuf};

use embedded_dotfiles::BATTERY_ASSETS;
use typed_fs_rs::{EmbeddedDirectory, EmbeddedFile};
use xshell::cmd;

use crate::{
    Context, Footprint, Module, ModuleResult, Need, Package, ServiceScope, Setting,
    support::{read_system_bytes, read_system_file, verify_packages},
};

pub struct Battery;

/// `inayos`, whose package holds `inayos-low-battery`; UPower; and `notify-send`.
const PACKAGES: &[Package] = &[Package::Inayos, Package::Upower, Package::Libnotify];
/// The program that shows the notifications.
const PROGRAM: &str = "/usr/bin/inayos-low-battery";
const NOTIFY: &str = "inayos-low-battery.service";
const UPOWER: &str = "upower.service";
/// Where UPower keeps whether the charge limit is on: `1` or `0`. It applies the limit at
/// each start, on the batteries that have one, and Plasma's power settings change it.
const CHARGE_LIMIT: &str = "/var/lib/upower/charging-threshold-status";
/// Plasma's number for doing nothing, in its list of battery and button actions.
const NO_ACTION: &str = "0";

/// What Plasma does at its critical level, 5 %. Its own choice is to sleep, and a sleeping
/// computer runs the battery down to a sudden power loss.
fn critical_action() -> Setting {
    Setting::kde(
        "powerdevilrc",
        &["BatteryManagement"],
        "BatteryCriticalAction",
    )
}

/// Each embedded file with the absolute path it is installed at.
fn files() -> Vec<(PathBuf, &'static EmbeddedFile)> {
    BATTERY_ASSETS
        .files()
        .into_iter()
        .map(|file| (Path::new("/").join(file.path_from_root), file))
        .collect()
}

fn is_current(ctx: &Context, path: &Path, file: &EmbeddedFile) -> ModuleResult<bool> {
    let path = path.to_str().ok_or("a battery path is not UTF-8")?;
    Ok(read_system_bytes(ctx, path)?.as_deref() == Some(file.content))
}

impl Module for Battery {
    fn name(&self) -> &'static str {
        "battery"
    }

    fn needs(&self) -> &'static [Need] {
        // The repository module installs the inayos package, which holds inayos-low-battery.
        &[
            Need::Hard("base"),
            Need::Hard("inayos-repository"),
            Need::Hard("kde-plasma"),
        ]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint {
            packages: PACKAGES.to_vec(),
            settings: vec![critical_action()],
        }
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        ctx.install_packages(PACKAGES)?;
        let mut changed = false;
        for (path, file) in files() {
            if !is_current(ctx, &path, file)? {
                ctx.write_system_file(&path, file.content, "0644")?;
                changed = true;
            }
        }
        // A limit that the person turned off in Plasma's settings stays off.
        if read_system_file(ctx, CHARGE_LIMIT)?.is_none() {
            ctx.write_system_file(Path::new(CHARGE_LIMIT), b"1", "0640")?;
            changed = true;
        }
        ctx.set(critical_action(), NO_ACTION)?;
        if changed {
            // UPower reads its configuration and the charge limit when it starts.
            let _ = ctx.on_running_system("restarting UPower", || {
                ctx.restart_service(UPOWER, ServiceScope::System).map(drop)
            })?;
        }
        ctx.enable_service(NOTIFY, ServiceScope::User)?;
        if ctx.graphical_session()? {
            ctx.reload_user_manager()?;
        }
        Ok(())
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        verify_packages(ctx, PACKAGES)?;
        if !ctx.succeeds(cmd!(ctx.shell, "test -x {PROGRAM}"))? {
            return Err(format!("{PROGRAM} is missing").into());
        }
        for (path, file) in files() {
            if !is_current(ctx, &path, file)? {
                return Err(
                    format!("{} does not hold the InayOS battery file", path.display()).into(),
                );
            }
        }
        if read_system_file(ctx, CHARGE_LIMIT)?.is_none() {
            return Err(format!("{CHARGE_LIMIT} is missing, so the charge limit is off").into());
        }
        if critical_action().read(ctx)?.as_deref() != Some(NO_ACTION) {
            return Err("Plasma acts by itself when the battery is critical".into());
        }
        if !ctx.service_state(NOTIFY, ServiceScope::User)?.enabled {
            return Err(format!("{NOTIFY} is not enabled").into());
        }
        Ok(())
    }

    fn remove(&self, _ctx: &Context) -> ModuleResult {
        Ok(())
    }
}
