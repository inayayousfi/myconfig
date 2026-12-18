//! KDE Plasma with Breeze Dark in the Lilas colors, the pink accent, IBM Plex fonts, the
//! MacTahoe cursor, video wallpapers, a top bar and a dock.
use std::{
    fs,
    path::{Path, PathBuf},
};

use embedded_dotfiles::{KDE_PLASMA_ASSETS, WALLPAPER_ASSETS};
use typed_fs_rs::EmbeddedDirectory;
use xshell::cmd;

use crate::{
    Applied, Context, Footprint, Module, ModuleResult, Need, Package, ServiceScope, Setting,
    deploy::verify_package,
    plasma_version::require_supported_plasma,
    support::{
        require_executable, require_file, require_programs, user_runtime_directory,
        verify_packages, with_temporary_directory,
    },
};

pub struct KdePlasma;

/// Ark opens archives from Dolphin and adds its Extract and Compress entries to Dolphin's
/// context menu. It reads and writes 7z archives through the 7-Zip program. Noto CJK
/// draws Chinese, Japanese and Korean text, which the IBM Plex fonts lack.
const PACKAGES: &[Package] = &[
    Package::PlexFonts,
    Package::BlexMonoFont,
    Package::NotoFontsCjk,
    Package::Libinput,
    Package::Ark,
    Package::SevenZip,
    Package::SmartVideoWallpaper,
    Package::Qt6MultimediaFfmpeg,
    // The display scale script reads the display configuration with it.
    Package::Jq,
];
/// The Plasma desktop, package by package: what `plasma-meta` holds, without the
/// browser integration, and with the disk health monitor, the crash reporter and the
/// Flatpak permissions page.
const PLASMA: &[Package] = &[
    Package::Aurorae,
    Package::Bluedevil,
    Package::Breeze,
    Package::BreezeGtk,
    Package::Kactivitymanagerd,
    Package::KdeCliTools,
    Package::Kdecoration,
    Package::KdeGtkConfig,
    Package::KdeplasmaAddons,
    Package::Kglobalacceld,
    Package::Kinfocenter,
    Package::Kmenuedit,
    Package::Knighttime,
    Package::Kpipewire,
    Package::Kscreen,
    Package::Kscreenlocker,
    Package::Ksystemstats,
    Package::KwalletPam,
    Package::Kwayland,
    Package::Kwin,
    Package::LayerShellQt,
    Package::Libkscreen,
    Package::Libksysguard,
    Package::Libplasma,
    Package::Milou,
    Package::OceanSoundTheme,
    Package::PlasmaActivities,
    Package::PlasmaActivitiesStats,
    Package::PlasmaDesktop,
    Package::PlasmaFirewall,
    Package::PlasmaIntegration,
    Package::PlasmaLoginManager,
    Package::PlasmaNm,
    Package::PlasmaPa,
    Package::PlasmaSystemmonitor,
    Package::PlasmaThunderbolt,
    Package::PlasmaWorkspace,
    Package::PolkitKdeAgent,
    Package::Powerdevil,
    Package::Spectacle,
    Package::Systemsettings,
    Package::Union,
    Package::XdgDesktopPortalKde,
    Package::PlasmaDisks,
    Package::Drkonqi,
    Package::FlatpakKcm,
];
/// The global theme of the `plasma` package: Breeze Dark's settings, with the top bar and
/// dock as the layout that Plasma builds when it starts with no desktops.
const LOOK_AND_FEEL: &str = "inayos.desktop";
/// The dark lilac scheme that the `plasma` package installs, in place of the blue-grey of
/// Breeze Dark.
const COLOR_SCHEME: &str = "Lilas";
/// The pink that Black & Pink uses in the terminal and Zsh.
const ACCENT_COLOR: &str = "255,78,173";
/// The rounded macOS Tahoe pointer, from vinceliuice's MacTahoe icon theme, in place of the
/// Breeze pointer.
const CURSOR_THEME: &str = "MacTahoe-cursors";
/// MacTahoe draws a smaller arrow than Breeze at the same size: at 32 its arrow is a little
/// larger than the Breeze arrow at 24.
const CURSOR_SIZE: &str = "32";
/// Where the cursor theme goes. Plasma's cursor tool does not look in
/// `~/.local/share/icons`, so the theme goes to the system folder.
const CURSOR_FOLDER: &str = "/usr/share/icons";
const LIBINPUT_PLUGINS: &str = "/etc/libinput/plugins";
const LAYOUT_SERVICE: &str = "inayos-plasma-layout.service";
/// Scales every display at login; the KWin script `inayos-panels` runs it again when
/// displays change.
const SCALE_SERVICE: &str = "inayos-display-scale.service";
const SCALE_COMMAND: &str = ".local/bin/inayos-display-scale";
/// KWin keeps each display's scale in this file.
const OUTPUT_CONFIG: &str = ".config/kwinoutputconfig.json";
/// Plasma Login Manager, the login screen.
const LOGIN_SERVICE: &str = "plasmalogin.service";
const WINDOW_RULE: &str = "inayos-picture-in-picture";

const LAYOUT_COMMAND: &str = ".local/bin/inayos-plasma-layout";
const PANEL_SCRIPT: &str = ".local/share/kwin/scripts/inayos-panels/metadata.json";
const PANEL_SCRIPT_ID: &str = "inayos-panels";

/// Where the video wallpapers go. The layout script reads the desktop video from there.
const WALLPAPERS: &str = ".local/share/wallpapers/inayos";
const VIDEO_WALLPAPER: &str = "luisbocanegra.smart.video.wallpaper.reborn";
const LOCK_SCREEN_VIDEO: &str = "lofi-pink-town.mp4";

/// The fonts that the `plasma` package's fontconfig file makes the defaults for programs
/// that ask for a kind of font instead of naming one.
const FONT_KINDS: [(&str, &str); 3] = [
    ("sans-serif", "IBM Plex Sans"),
    ("serif", "IBM Plex Serif"),
    ("monospace", "BlexMono Nerd Font Mono"),
];

/// Every KDE key this module sets, with its value. The window rule keys are separate,
/// because the rule list depends on the rules already present.
pub(crate) fn kde_settings() -> Vec<(Setting, &'static str)> {
    let font = "IBM Plex Sans,12,-1,5,50,0,0,0,0,0";
    let fixed = "BlexMono Nerd Font Mono,12,-1,5,50,0,0,0,0,0";
    let small = "IBM Plex Sans,10,-1,5,50,0,0,0,0,0";
    let mut settings = Vec::new();
    let mut add = |file: &str, groups: &[&str], key: &str, value: &'static str| {
        settings.push((Setting::kde(file, groups, key), value));
    };
    for (group, key, value) in [
        ("General", "font", font),
        ("General", "fixed", fixed),
        ("General", "menuFont", font),
        ("General", "toolBarFont", font),
        ("General", "smallestReadableFont", small),
        ("WM", "activeFont", font),
        ("KDE", "AnimationDurationFactor", "0.25"),
        ("KDE", "SingleClick", "true"),
    ] {
        add("kdeglobals", &[group], key, value);
    }
    for (group, key, value) in [
        ("Windows", "PerOutputVirtualDesktops", "true"),
        ("Windows", "ElectricBorderPushbackPixels", "0"),
        ("EdgeBarrier", "CornerBarrier", "false"),
        ("EdgeBarrier", "EdgeBarrier", "0"),
        ("Effect-overview", "BorderActivate", "9"),
        ("Plugins", "inayos-panelsEnabled", "true"),
        // A light blur behind see-through bars and menus, so the wallpaper still shows.
        ("Effect-blur", "BlurStrength", "3"),
    ] {
        add("kwinrc", &[group], key, value);
    }
    // Plasma turns on Do Not Disturb while a window is fullscreen, which hides every
    // notification until the window leaves fullscreen.
    add(
        "plasmanotifyrc",
        &["DoNotDisturb"],
        "WhenFullscreen",
        "false",
    );
    add(
        "kglobalshortcutsrc",
        &["services", "org.kde.krunner.desktop"],
        "_launch",
        "Search\tAlt+F2\tMeta+Space",
    );
    add(
        "baloofilerc",
        &["Basic Settings"],
        "Indexing-Enabled",
        "false",
    );
    // KRunner opens in the middle of the screen and completes from its history at once.
    add("krunnerrc", &["General"], "FreeFloating", "true");
    add(
        "krunnerrc",
        &["General"],
        "historyBehavior",
        "ImmediateCompletion",
    );
    add("dolphinrc", &["MainWindow"], "MenuBar", "Disabled");
    add(
        "dolphinrc",
        &["KFileDialog Settings"],
        "Places Icons Auto-resize",
        "false",
    );
    add(
        "dolphinrc",
        &["KFileDialog Settings"],
        "Places Icons Static Size",
        "22",
    );
    // The open and save dialogs show hidden files in a detailed tree.
    for (key, value) in [
        ("Allow Expansion", "false"),
        ("Automatically select filename extension", "true"),
        ("Breadcrumb Navigation", "true"),
        ("Show Full Path", "false"),
        ("Show Inline Previews", "true"),
        ("Show Preview", "false"),
        ("Show Speedbar", "true"),
        ("Show hidden files", "true"),
        ("Sort by", "Name"),
        ("Sort directories first", "true"),
        ("Sort hidden files last", "false"),
        ("Sort reversed", "false"),
        ("View Style", "DetailTree"),
    ] {
        add("kdeglobals", &["KFileDialog Settings"], key, value);
    }
    add("plasmaparc", &["General"], "RaiseMaximumVolume", "true");
    // Breeze draws its menus see-through, and KWin blurs what shows behind them.
    add("breezerc", &["Style"], "MenuOpacity", "80");
    // On external power the laptop keeps running with the lid closed. On battery closing
    // the lid sleeps, also while an external display is connected.
    add(
        "powerdevilrc",
        &["AC", "SuspendAndShutdown"],
        "LidAction",
        "0",
    );
    for state in ["Battery", "LowBattery"] {
        add(
            "powerdevilrc",
            &[state, "SuspendAndShutdown"],
            "LidAction",
            "1",
        );
        add(
            "powerdevilrc",
            &[state, "SuspendAndShutdown"],
            "InhibitLidActionWhenExternalMonitorPresent",
            "false",
        );
    }
    for (device, key, value) in [
        ("Pointer", "PointerAcceleration", "1.000"),
        ("Pointer", "PointerAccelerationProfile", "1"),
        ("Touchpad", "PointerAcceleration", "1.000"),
        ("Touchpad", "PointerAccelerationProfile", "1"),
        ("Touchpad", "NaturalScroll", "true"),
        ("Touchpad", "TapDragLock", "true"),
        ("Touchpad", "ClickMethod", "2"),
    ] {
        add("kcminputrc", &["Libinput", "Defaults", device], key, value);
    }
    // libinput enables button scrolling on the Wooting Two HE mouse device by default. It
    // holds every middle-button press until release, so no program ever sees the middle
    // button held down.
    add(
        "kcminputrc",
        &[
            "Libinput",
            "12771",
            "4657",
            "Wooting Wooting Two HE (ARM) Mouse",
        ],
        "ScrollMethod",
        "0",
    );
    add("kcminputrc", &["Mouse"], "cursorSize", CURSOR_SIZE);
    // A US layout whose right Alt is the Compose key: press and release it, then type a
    // sequence such as ' e for é. The login and lock screens keep the system layout.
    for (key, value) in [
        ("Use", "true"),
        ("LayoutList", "us"),
        ("ResetOldOptions", "true"),
        ("Options", "compose:ralt"),
    ] {
        add("kxkbrc", &["Layout"], key, value);
    }
    settings
}

/// The picture-in-picture window rule. KWin rule values: `titlematch` 3 is a regular
/// expression, and a rule type of 2 forces the property. Firefox titles its French player
/// "Incrustation vidéo".
/// The KWin shortcuts this module sets. Each value is the keys, KWin's default keys and a
/// label, separated by commas; KWin rewrites the label in the session's language.
pub(crate) fn kwin_shortcuts() -> Vec<(Setting, &'static str)> {
    [
        // Meta and the arrows move between desktops and open Overview, as on macOS. The
        // windows stay maximized, so the keys no longer tile them to a side.
        (
            "Switch One Desktop to the Left",
            "Meta+Left\tMeta+Ctrl+Left,Meta+Ctrl+Left,Switch One Desktop to the Left",
        ),
        (
            "Switch One Desktop to the Right",
            "Meta+Right\tMeta+Ctrl+Right,Meta+Ctrl+Right,Switch One Desktop to the Right",
        ),
        ("Overview", "Meta+Up,Meta+W,Toggle Overview"),
        (
            "Window Quick Tile Left",
            "none,Meta+Left,Quick Tile Window to the Left",
        ),
        (
            "Window Quick Tile Right",
            "none,Meta+Right,Quick Tile Window to the Right",
        ),
        (
            "Window Quick Tile Top",
            "none,Meta+Up,Quick Tile Window to the Top",
        ),
    ]
    .into_iter()
    .map(|(key, value)| (Setting::kde("kglobalshortcutsrc", &["kwin"], key), value))
    .collect()
}

/// The keys of a KWin shortcut value, without its default keys and its label.
fn shortcut_keys(value: &str) -> &str {
    value.split(',').next().unwrap_or_default()
}

fn window_rule_settings() -> Vec<(Setting, &'static str)> {
    [
        (
            "Description",
            "Hide picture-in-picture windows from screen capture",
        ),
        ("title", "(?i)picture[ -]?in[ -]?picture|incrustation vidéo"),
        ("titlematch", "3"),
        ("excludefromcapture", "true"),
        ("excludefromcapturerule", "2"),
    ]
    .into_iter()
    .map(|(key, value)| (Setting::kde("kwinrulesrc", &[WINDOW_RULE], key), value))
    .collect()
}

/// KWin's list of rules in `[General]`: `Order` in a file that KWin rewrote in its newer
/// form, else `rules`, which `count` accompanies.
fn rule_list(ordered: bool) -> Setting {
    let key = if ordered { "Order" } else { "rules" };
    Setting::kde("kwinrulesrc", &["General"], key)
}

/// Whether the rule file lists its rules under `Order`.
fn rules_ordered(ctx: &Context) -> ModuleResult<bool> {
    Ok(rule_list(true).read(ctx)?.is_some())
}

fn configure_window_rules(ctx: &Context) -> ModuleResult {
    for (setting, value) in window_rule_settings() {
        ctx.set(setting, value)?;
    }
    let ordered = rules_ordered(ctx)?;
    let current = rule_list(ordered).read(ctx)?.unwrap_or_default();
    let mut rules: Vec<&str> = current.split(',').filter(|rule| !rule.is_empty()).collect();
    if !rules.contains(&WINDOW_RULE) {
        rules.push(WINDOW_RULE);
    }
    ctx.set(rule_list(ordered), &rules.join(","))?;
    if ordered {
        return Ok(());
    }
    ctx.set(
        Setting::kde("kwinrulesrc", &["General"], "count"),
        &rules.len().to_string(),
    )
}

/// Sets the GTK cursor size inside files that already have a size line. Plasma's theme
/// tool updates the KDE and X11 settings, but leaves these generated GTK settings at the
/// old size in an existing session.
pub(crate) fn set_gtk_cursor_size(ctx: &Context) -> ModuleResult {
    for (relative, prefix) in [
        (".gtkrc-2.0", "gtk-cursor-theme-size="),
        (".config/gtk-3.0/settings.ini", "gtk-cursor-theme-size="),
        (".config/gtk-4.0/settings.ini", "gtk-cursor-theme-size="),
        (".config/xsettingsd/xsettingsd.conf", "Gtk/CursorThemeSize "),
    ] {
        let file = ctx.home.join(relative);
        if !file.is_file() {
            continue;
        }
        let original = fs::read_to_string(&file)?;
        let updated: String = original
            .split_inclusive('\n')
            .map(|line| {
                let content = line.trim_end_matches('\n');
                match content.strip_prefix(prefix) {
                    Some(size)
                        if !size.is_empty() && size.bytes().all(|byte| byte.is_ascii_digit()) =>
                    {
                        format!("{prefix}{CURSOR_SIZE}{}", &line[content.len()..])
                    }
                    _ => line.to_owned(),
                }
            })
            .collect();
        ctx.write_file(&file, updated.as_bytes(), false)?;
    }
    Ok(())
}

/// Unpacks the MacTahoe theme into the system icon folder. The archive keeps the theme's
/// links between cursor names, which the embedded files would turn into copies.
fn install_cursor_theme(ctx: &Context) -> ModuleResult {
    let sh = ctx.shell;
    let theme = Path::new(CURSOR_FOLDER).join(CURSOR_THEME);
    if ctx.succeeds(cmd!(sh, "sudo test -e {theme}"))? {
        return Ok(());
    }
    with_temporary_directory("cursor-theme", |directory| {
        let archive = directory.join("mactahoe-cursors.tar.xz");
        fs::write(
            &archive,
            KDE_PLASMA_ASSETS.cursors.mactahoe_cursors_tar_xz.content,
        )?;
        ctx.created(&theme, true)?;
        ctx.run(cmd!(
            sh,
            "sudo tar -xJf {archive} -C {CURSOR_FOLDER} --no-same-owner"
        ))
    })
}

fn configure_cursor(ctx: &Context) -> ModuleResult {
    install_cursor_theme(ctx)?;
    ctx.set(Setting::CursorTheme, CURSOR_THEME)?;
    set_gtk_cursor_size(ctx)?;
    // Without dconf, GSettings keeps no value between sessions.
    if ctx.find_program("gsettings").is_ok()
        && ctx.find_program("dconf").is_ok()
        && ctx
            .read(cmd!(
                ctx.shell,
                "gsettings list-keys org.gnome.desktop.interface"
            ))
            .is_ok_and(|keys| keys.lines().any(|key| key == "cursor-size"))
    {
        ctx.set(
            Setting::Gsettings {
                schema: "org.gnome.desktop.interface".to_owned(),
                key: "cursor-size".to_owned(),
            },
            CURSOR_SIZE,
        )?;
    }
    Ok(())
}

fn require_default_fonts(ctx: &Context) -> ModuleResult {
    let format = "%{family[0]}";
    for (kind, family) in FONT_KINDS {
        let resolved = ctx.read(cmd!(ctx.shell, "fc-match -f {format} {kind}"))?;
        if resolved != family {
            return Err(format!("{kind} resolves to {resolved} instead of {family}").into());
        }
    }
    // fontconfig numbers the red, green, blue stripe order 1.
    let rgba_format = "%{rgba}";
    let rgba = ctx.read(cmd!(ctx.shell, "fc-match -f {rgba_format} sans-serif"))?;
    if rgba != "1" {
        return Err(format!("fonts use rgba {rgba} instead of subpixel rgb (1)").into());
    }
    Ok(())
}

/// The video wallpapers, as their installed path and contents.
fn wallpapers(home: &Path) -> Vec<(PathBuf, &'static [u8])> {
    WALLPAPER_ASSETS
        .files()
        .into_iter()
        .map(|file| {
            (
                home.join(WALLPAPERS).join(file.path_from_root),
                file.content,
            )
        })
        .collect()
}

/// The video wallpaper's list of videos, in the JSON form that its settings page writes.
fn video_list(video: &Path) -> String {
    format!(
        r#"[{{"filename":"file://{}","enabled":true,"loop":true}}]"#,
        video.display()
    )
}

/// The lock screen plays the lofi town video, muted, through the video wallpaper.
fn lock_screen_settings(home: &Path) -> Vec<(Setting, String)> {
    let video = home.join(WALLPAPERS).join(LOCK_SCREEN_VIDEO);
    let general = ["Greeter", "Wallpaper", VIDEO_WALLPAPER, "General"];
    vec![
        (
            Setting::kde("kscreenlockerrc", &["Greeter"], "WallpaperPlugin"),
            VIDEO_WALLPAPER.to_owned(),
        ),
        (
            Setting::kde("kscreenlockerrc", &general, "VideoUrls"),
            video_list(&video),
        ),
    ]
}

/// The libinput plugins, as their installed path and contents.
fn libinput_plugins() -> Vec<(std::path::PathBuf, &'static [u8])> {
    KDE_PLASMA_ASSETS
        .libinput
        .files()
        .into_iter()
        .filter_map(|file| {
            let name = Path::new(file.path_from_root).file_name()?;
            Some((Path::new(LIBINPUT_PLUGINS).join(name), file.content))
        })
        .collect()
}

impl Module for KdePlasma {
    fn name(&self) -> &'static str {
        "kde-plasma"
    }

    fn needs(&self) -> &'static [Need] {
        &[Need::Hard("base"), Need::Hard("plasma-version")]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint {
            packages: [PLASMA, PACKAGES].concat(),
            settings: Vec::new(),
        }
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        let sh = ctx.shell;
        require_supported_plasma(ctx)?;
        ctx.install_packages(PLASMA)?;
        ctx.install_packages(PACKAGES)?;
        require_programs(
            ctx,
            &[
                "plasma-apply-colorscheme",
                "plasma-apply-cursortheme",
                "plasma-apply-lookandfeel",
                "kwriteconfig6",
                "kreadconfig6",
                "qdbus6",
                "fc-match",
                "systemctl",
                "sudo",
                "tar",
            ],
        )?;
        ctx.enable_service(LOGIN_SERVICE, ServiceScope::System)?;
        ctx.deploy_config("plasma")?;
        let home = ctx.home;
        require_executable(&home.join(LAYOUT_COMMAND))?;
        require_executable(&home.join(SCALE_COMMAND))?;
        require_file(&home.join(PANEL_SCRIPT))?;

        for (path, contents) in libinput_plugins() {
            ctx.write_system_file(&path, contents, "0644")?;
        }
        for (path, contents) in wallpapers(home) {
            ctx.write_file(&path, contents, false)?;
        }
        require_default_fonts(ctx)?;

        // The global theme applies the Breeze Dark colors, so the scheme comes after it,
        // and the accent after the scheme, which it recolors.
        ctx.set(Setting::LookAndFeel, LOOK_AND_FEEL)?;
        ctx.set(Setting::ColorScheme, COLOR_SCHEME)?;
        ctx.set(Setting::AccentColor, ACCENT_COLOR)?;
        for (setting, value) in lock_screen_settings(home) {
            ctx.set(setting, &value)?;
        }
        for (setting, value) in kde_settings().into_iter().chain(kwin_shortcuts()) {
            ctx.set(setting, value)?;
        }
        configure_window_rules(ctx)?;
        configure_cursor(ctx)?;

        let runtime = user_runtime_directory(ctx)?;
        // The running Plasma session is reached through its runtime folder and bus.
        let session = || {
            let bus = sh
                .var_os("DBUS_SESSION_BUS_ADDRESS")
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| format!("unix:path={}/bus", runtime.display()).into());
            (
                sh.push_env("XDG_RUNTIME_DIR", &runtime),
                sh.push_env("DBUS_SESSION_BUS_ADDRESS", bus),
            )
        };
        {
            let _session = session();
            ctx.reload_user_manager()?;
            // The installed system's KWin reads the new settings when it starts.
            let _ = ctx.on_running_system("reconfigure the running KWin", || {
                if ctx.succeeds(cmd!(sh, "qdbus6 org.kde.KWin /KWin"))? {
                    // KWin keeps a loaded script's code in memory, and reconfigure
                    // loads only the enabled scripts that are not loaded, so the new
                    // file runs only after an unload.
                    ctx.run(cmd!(
                        sh,
                        "qdbus6 org.kde.KWin /Scripting org.kde.kwin.Scripting.unloadScript {PANEL_SCRIPT_ID}"
                    ))?;
                    ctx.run(cmd!(
                        sh,
                        "qdbus6 org.kde.KWin /KWin org.kde.KWin.reconfigure"
                    ))?;
                }
                Ok(())
            })?;
        }

        // The layout script rewrites the panel layout and records its own version.
        ctx.record_setting(Setting::PlasmaPanels {
            runtime: runtime.to_string_lossy().into_owned(),
        })?;
        ctx.record_path(&crate::state::state_directory(home).join("plasma-layout-version"))?;
        // The scale script changes the scales that KWin keeps in its display file.
        ctx.record_path(&home.join(OUTPUT_CONFIG))?;
        ctx.enable_service(SCALE_SERVICE, ServiceScope::User)?;
        let scale = home.join(SCALE_COMMAND);
        match ctx.run_status(cmd!(sh, "{scale}"))? {
            Some(0) => ctx.note("Scaled every display from its pixel density"),
            // The scale script exits with 75 when the display configuration is unreadable.
            Some(75) => ctx.note(
                "The display configuration is unreadable; the displays will scale at the next KDE Plasma login",
            ),
            code => return Err(format!("display scale failed with exit code {code:?}").into()),
        }
        // Undone before the panels, so the layout service cannot replace the restored
        // panels.
        ctx.enable_service(LAYOUT_SERVICE, ServiceScope::User)?;
        let layout = home.join(LAYOUT_COMMAND);
        let applied = ctx.on_running_system("apply the KDE Plasma top bar and dock", || {
            let _session = session();
            match ctx.run_status(cmd!(sh, "{layout}").env("INAYOS_PLASMA_ENSURE_OVERVIEW", "1"))? {
                Some(0) => {
                    ctx.note("Applied the KDE Plasma top bar and dock");
                    Ok(())
                }
                // The layout script exits with 75 when Plasma is not running.
                Some(75) => {
                    ctx.note(
                        "KDE Plasma is not active; the top bar and dock will apply at the next KDE Plasma login",
                    );
                    Ok(())
                }
                code => Err(format!("KDE Plasma layout failed with exit code {code:?}").into()),
            }
        })?;
        if applied == Applied::Deferred {
            ctx.note("The top bar and dock will apply at the first KDE Plasma login");
        }
        Ok(())
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        require_supported_plasma(ctx)?;
        verify_packages(ctx, PLASMA)?;
        verify_packages(ctx, PACKAGES)?;
        verify_package(ctx, "plasma")?;
        // The plugins are system files, so root checks them, as it wrote them.
        for (path, _) in libinput_plugins() {
            if !ctx.succeeds(cmd!(ctx.shell, "sudo test -f {path}"))? {
                return Err(format!("required file is missing: {}", path.display()).into());
            }
        }
        let cursor = Path::new(CURSOR_FOLDER)
            .join(CURSOR_THEME)
            .join("cursors/default");
        if !ctx.succeeds(cmd!(ctx.shell, "sudo test -e {cursor}"))? {
            return Err(format!("required file is missing: {}", cursor.display()).into());
        }
        require_default_fonts(ctx)?;
        for (path, _) in wallpapers(ctx.home) {
            require_file(&path)?;
        }
        for (setting, value) in lock_screen_settings(ctx.home) {
            if setting.read(ctx)?.as_deref() != Some(value.as_str()) {
                return Err(format!("{} is not {value}", setting.describe()).into());
            }
        }
        for (setting, value) in [
            (Setting::LookAndFeel, LOOK_AND_FEEL),
            (Setting::ColorScheme, COLOR_SCHEME),
            (Setting::AccentColor, ACCENT_COLOR),
            (Setting::CursorTheme, CURSOR_THEME),
        ]
        .into_iter()
        .chain(kde_settings())
        .chain(window_rule_settings())
        {
            if setting.read(ctx)?.as_deref() != Some(value) {
                return Err(format!("{} is not {value}", setting.describe()).into());
            }
        }
        for (setting, value) in kwin_shortcuts() {
            let keys = setting.read(ctx)?;
            if keys.as_deref().map(shortcut_keys) != Some(shortcut_keys(value)) {
                return Err(
                    format!("{} is not {}", setting.describe(), shortcut_keys(value)).into(),
                );
            }
        }
        let rules = rule_list(rules_ordered(ctx)?)
            .read(ctx)?
            .unwrap_or_default();
        if !rules.split(',').any(|rule| rule == WINDOW_RULE) {
            return Err(format!("the KWin rule list lacks {WINDOW_RULE}").into());
        }
        if !ctx
            .service_state(LOGIN_SERVICE, ServiceScope::System)?
            .enabled
        {
            return Err(format!("{LOGIN_SERVICE} is not enabled").into());
        }
        ctx.run(cmd!(
            ctx.shell,
            "systemctl --user --quiet is-enabled {LAYOUT_SERVICE}"
        ))?;
        require_executable(&ctx.home.join(SCALE_COMMAND))?;
        ctx.run(cmd!(
            ctx.shell,
            "systemctl --user --quiet is-enabled {SCALE_SERVICE}"
        ))
    }

    fn remove(&self, _ctx: &Context) -> ModuleResult {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::shortcut_keys;

    #[test]
    fn a_shortcut_is_checked_by_its_keys_whatever_the_label_language() {
        let written = "Meta+Up,Meta+W,Toggle Overview";
        let rewritten = "Meta+Up,Meta+W,Basculer vers l'aperçu";
        assert_eq!(shortcut_keys(written), shortcut_keys(rewritten));
        assert_ne!(
            shortcut_keys(written),
            shortcut_keys("Meta+W,Meta+W,Toggle Overview")
        );
    }
}
