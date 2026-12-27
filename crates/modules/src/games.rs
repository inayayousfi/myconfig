//! The game launchers, and the one folder of Proton versions that they share.
//!
//! ProtonPlus installs the Proton versions into Steam's `compatibilitytools.d`, where Steam,
//! Heroic, Lutris and umu look for them. Its `Latest` version keeps one folder name through
//! its updates, so Lutris and Heroic name it as their default.
use std::{
    fs,
    path::{Path, PathBuf},
};

use xshell::cmd;

use crate::{
    Context, Footprint, Module, ModuleResult, Need, Package, Setting, Update, drivers::multilib,
    support::verify_packages,
};

pub struct Games;

const PACKAGES: &[Package] = &[
    Package::Steam,
    Package::EpicGamesLauncher,
    Package::HeroicGamesLauncher,
    Package::Lutris,
    Package::UmuLauncher,
    Package::Protonplus,
    Package::Mangohud,
    Package::Lib32Mangohud,
];

const STEAM: &str = ".local/share/Steam";
/// The files by which ProtonPlus recognizes Steam. Steam downloads them the first time it
/// starts.
const STEAM_MARKERS: [&str; 2] = ["steamclient.dll", "steamclient64.dll"];
/// Proton-GE's newest version, as ProtonPlus names its folder.
const LATEST: &str = "Proton-GE Latest";

/// Lutris's defaults for the Windows games of every source.
const LUTRIS_WINE: &str = ".config/lutris/runners/wine.yml";
const HEROIC_CONFIG: &str = ".config/heroic/config.json";

fn proton(ctx: &Context) -> PathBuf {
    ctx.home
        .join(STEAM)
        .join("compatibilitytools.d")
        .join(LATEST)
}

fn heroic(key: &str) -> Setting {
    Setting::JsonKey {
        file: HEROIC_CONFIG.to_owned(),
        key: key.to_owned(),
    }
}

/// Heroic's defaults: the format of its configuration file, the Steam folder where it looks
/// for Proton versions and downloads its own, and the version that new games get. Heroic
/// looks in the Steam folder only once Steam has started, and downloads another Proton when
/// it finds none, so the shared version is also in its list of added versions.
fn heroic_defaults(ctx: &Context) -> [(Setting, String); 5] {
    let steam = ctx.home.join(STEAM);
    let program = proton(ctx).join("proton");
    let version = serde_json::json!({
        "bin": program,
        "name": LATEST,
        "type": "proton",
    });
    [
        (heroic("version"), serde_json::json!("v0").to_string()),
        (
            heroic("defaultSettings.defaultSteamPath"),
            serde_json::json!(steam).to_string(),
        ),
        (
            heroic("defaultSettings.downloadProtonToSteam"),
            serde_json::json!(true).to_string(),
        ),
        (
            heroic("defaultSettings.customWinePaths"),
            serde_json::json!([program]).to_string(),
        ),
        (heroic("defaultSettings.wineVersion"), version.to_string()),
    ]
}

/// Creates the file `path`, and reports whether it was missing.
fn create_missing(path: &Path) -> ModuleResult<bool> {
    match fs::File::create_new(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Runs `action` while ProtonPlus recognizes Steam, also before Steam's first start: the
/// marker files that are missing exist, empty, only while it runs.
fn with_steam_recognized(ctx: &Context, action: impl FnOnce() -> ModuleResult) -> ModuleResult {
    let steam = ctx.home.join(STEAM);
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

impl Module for Games {
    fn name(&self) -> &'static str {
        "games"
    }

    /// The drivers module installs the Vulkan driver of the graphics card. Without it,
    /// pacman satisfies Steam's need for one with the first driver of its list.
    fn needs(&self) -> &'static [Need] {
        &[Need::Hard("base"), Need::Hard(crate::Drivers::NAME)]
    }

    fn footprint(&self, ctx: &Context) -> Footprint {
        let mut settings = vec![multilib()];
        settings.extend(heroic_defaults(ctx).map(|(setting, _)| setting));
        Footprint {
            packages: PACKAGES.to_vec(),
            settings,
        }
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        let sh = ctx.shell;
        ctx.install_packages(PACKAGES)?;
        let proton = proton(ctx);
        if !proton.join("proton").exists() {
            ctx.created(&proton, false)?;
            with_steam_recognized(ctx, || {
                ctx.run(cmd!(sh, "protonplus install steam-system proton-ge latest"))
            })?;
        }
        // Each launcher rewrites its own file when the person changes a default, and that
        // choice stays.
        let lutris = ctx.home.join(LUTRIS_WINE);
        if !lutris.exists() {
            let defaults = format!("wine:\n  version: {LATEST}\n");
            ctx.write_file(&lutris, defaults.as_bytes(), false)?;
        }
        for (setting, value) in heroic_defaults(ctx) {
            if setting.read(ctx)?.is_none() {
                ctx.set(setting, &value)?;
            }
        }
        Ok(())
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        verify_packages(ctx, PACKAGES)?;
        let proton = proton(ctx);
        if !proton.join("proton").exists() {
            return Err(format!("{} holds no Proton", proton.display()).into());
        }
        if !ctx.home.join(LUTRIS_WINE).exists() {
            return Err(format!("~/{LUTRIS_WINE} does not name Lutris's Proton version").into());
        }
        for (setting, _) in heroic_defaults(ctx) {
            if setting.read(ctx)?.is_none() {
                return Err(format!("{} is not set", setting.describe()).into());
            }
        }
        Ok(())
    }

    fn remove(&self, _ctx: &Context) -> ModuleResult {
        Ok(())
    }

    fn updates(&self, ctx: &Context) -> ModuleResult<Vec<Update>> {
        if ctx.find_program("protonplus").is_err() || !proton(ctx).exists() {
            return Ok(Vec::new());
        }
        Ok(vec![Update {
            name: "Proton",
            run: |ctx| {
                with_steam_recognized(ctx, || {
                    ctx.run_in_terminal(cmd!(ctx.shell, "protonplus update steam-system"))
                })
            },
        }])
    }
}
