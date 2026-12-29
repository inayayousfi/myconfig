//! The Bibata Modern Classic pointer, in Plasma and in GTK programs.
use std::fs;

use xshell::cmd;

use crate::{
    Context, Footprint, Module, ModuleResult, Need, Package, Setting,
    support::{require_programs, verify_packages},
};

pub struct Cursor;

const PACKAGES: &[Package] = &[Package::BibataCursorTheme];
const THEME: &str = "Bibata-Modern-Classic";
const SIZE: &str = "24";

fn plasma_size() -> Setting {
    Setting::kde("kcminputrc", &["Mouse"], "cursorSize")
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
                        format!("{prefix}{SIZE}{}", &line[content.len()..])
                    }
                    _ => line.to_owned(),
                }
            })
            .collect();
        ctx.write_file(&file, updated.as_bytes(), false)?;
    }
    Ok(())
}

/// Sets the size that GTK programs read from GSettings.
fn set_gsettings_cursor_size(ctx: &Context) -> ModuleResult {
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
            SIZE,
        )?;
    }
    Ok(())
}

impl Module for Cursor {
    fn name(&self) -> &'static str {
        "cursor"
    }

    fn needs(&self) -> &'static [Need] {
        &[Need::Hard("base"), Need::Hard("kde-plasma")]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint {
            packages: PACKAGES.to_vec(),
            settings: vec![Setting::CursorTheme, plasma_size()],
        }
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        ctx.install_packages(PACKAGES)?;
        require_programs(
            ctx,
            &["plasma-apply-cursortheme", "kwriteconfig6", "kreadconfig6"],
        )?;
        // Applying the theme reads the size.
        ctx.set(plasma_size(), SIZE)?;
        ctx.set(Setting::CursorTheme, THEME)?;
        set_gtk_cursor_size(ctx)?;
        set_gsettings_cursor_size(ctx)
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        verify_packages(ctx, PACKAGES)?;
        for (setting, value) in [(Setting::CursorTheme, THEME), (plasma_size(), SIZE)] {
            if setting.read(ctx)?.as_deref() != Some(value) {
                return Err(format!("{} is not {value}", setting.describe()).into());
            }
        }
        Ok(())
    }

    fn remove(&self, _ctx: &Context) -> ModuleResult {
        Ok(())
    }
}
