//! Helium from the AUR, the browser, the look and behaviour chosen in its settings, and
//! the allowlist that lets 1Password talk to it.
//!
//! Helium keeps its settings in one JSON file that it rewrites whole while it runs, so
//! they are recorded settings rather than a package of files: `ctx.set` puts back the
//! previous values when the module is removed.
use std::{fs, path::Path};

use xshell::cmd;

use crate::{
    Context, Footprint, Module, ModuleResult, Need, Package, Setting, support::verify_packages,
};

pub struct Helium;

const PACKAGES: &[Package] = &[Package::HeliumBrowser];

/// The settings of Helium's first profile.
const PREFERENCES: &str = ".config/net.imput.helium/Default/Preferences";

/// The lock Helium holds while it runs, holding the hostname and the process number.
const LOCK: &str = ".config/net.imput.helium/SingletonLock";

/// The browsers 1Password for Linux may talk to. 1Password reads the file on each
/// connection and ignores it unless root alone can write it.
const ALLOWED_BROWSERS: &str = "/etc/1password/custom_allowed_browsers";

const ALLOWED_BROWSERS_CONTENTS: &str = "\
# Browsers that 1Password for Linux may talk to, one executable name per line.\n\
# Written by the myconfig helium module, which docs/helium.md describes.\n\
helium\n";

/// The look and behaviour chosen in Helium's own settings, as Helium stores them.
const CHOSEN: &[(&str, &str)] = &[
    // The zen layout: the tabs move to a sidebar on the left, and the location bar
    // floats over the page.
    ("helium.browser.zen_mode", "true"),
    ("helium.browser.layout", "2"),
    ("helium.browser.centered_location_bar", "true"),
    ("helium.browser.minimal_location_bar", "true"),
    ("helium.browser.vertical_right_aligned", "false"),
    ("helium.browser.zen_mode_top_chrome_pinned", "true"),
    ("helium.browser.new_tab_next_to_active", "true"),
    ("helium.browser.rounded_frame", "false"),
    // Helium draws its own window frame rather than the system one.
    ("browser.custom_chrome_frame", "true"),
    ("vertical_tabs.expand_on_hover", "true"),
    ("vertical_tabs.uncollapsed_width", "200"),
    // The home button, and the question of where a download goes.
    ("browser.show_home_button", "true"),
    ("download.prompt_for_download", "true"),
    // The previous session comes back at each start, with the pages of the last
    // window. Chromium's own choice is an empty start page.
    ("session.restore_on_startup", "1"),
    // The privacy signals sent to every site.
    ("enable_do_not_track", "true"),
    ("helium.global_privacy_control", "true"),
    // Colours from the Qt theme, which on this desktop is the Lilas scheme. Helium
    // stops Chromium from choosing a system theme by itself, so the value stays.
    ("extensions.theme.system_theme", "2"),
    // Extensions: the developer mode stays on, and a newly installed extension does
    // not land on the toolbar by itself.
    ("extensions.ui.developer_mode", "true"),
    ("extensions.pinned_by_default", "false"),
];

fn setting(key: &str) -> Setting {
    Setting::JsonKey {
        file: PREFERENCES.to_owned(),
        key: key.to_owned(),
    }
}

/// Whether Helium runs, from the lock it holds while it runs. A lock left by a crash
/// names a process number that no longer exists.
fn running(ctx: &Context) -> bool {
    let Ok(target) = fs::read_link(ctx.home.join(LOCK)) else {
        return false;
    };
    let Some(pid) = target
        .to_string_lossy()
        .rsplit('-')
        .next()
        .and_then(|pid| pid.parse::<u32>().ok())
    else {
        return false;
    };
    Path::new(&format!("/proc/{pid}")).exists()
}

impl Module for Helium {
    fn name(&self) -> &'static str {
        "helium"
    }

    fn needs(&self) -> &'static [Need] {
        &[Need::Hard("base")]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint {
            packages: PACKAGES.to_vec(),
            settings: CHOSEN.iter().map(|(key, _)| setting(key)).collect(),
        }
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        // Helium writes all of its settings as it exits, which would undo these.
        if running(ctx) {
            return Err(
                "Helium is running; close it, then install again so Helium keeps its settings"
                    .into(),
            );
        }
        ctx.install_packages(PACKAGES)?;
        // 1Password refuses a browser whose executable is not in this file, and Helium is
        // not a browser that 1Password knows: it writes the native messaging manifest of
        // the browsers it ships support for only.
        ctx.write_system_file(
            Path::new(ALLOWED_BROWSERS),
            ALLOWED_BROWSERS_CONTENTS.as_bytes(),
            "0644",
        )?;
        for (key, value) in CHOSEN {
            ctx.set(setting(key), value)?;
        }
        Ok(())
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        let sh = ctx.shell;
        let path = Path::new(ALLOWED_BROWSERS);
        let allowed = ctx
            .read_bytes(cmd!(sh, "sudo cat {path}"))
            .map_err(|error| format!("1Password's allowlist is unreadable: {error}"))?;
        if !String::from_utf8_lossy(&allowed)
            .lines()
            .any(|line| line.trim() == "helium")
        {
            return Err(format!("{} does not allow helium", path.display()).into());
        }
        verify_packages(ctx, PACKAGES)?;
        let mut differing = Vec::new();
        for (key, value) in CHOSEN {
            if setting(key).read(ctx)?.as_deref() != Some(*value) {
                differing.push(*key);
            }
        }
        if !differing.is_empty() {
            return Err(format!(
                "Helium does not hold {}; close Helium, then install again",
                differing.join(", ")
            )
            .into());
        }
        Ok(())
    }

    fn remove(&self, _ctx: &Context) -> ModuleResult {
        Ok(())
    }
}
