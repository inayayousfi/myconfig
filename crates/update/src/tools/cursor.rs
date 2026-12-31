//! The GNOME Adwaita SVG cursor theme installed from GNOME Shell releases.
use inayos_system::{
    System, SystemResult,
    adwaita_cursor::{self, theme_directory},
};

use crate::Update;

fn present(system: &System) -> SystemResult<bool> {
    Ok(theme_directory(system.home).join("version").is_file()
        && system.find_program("curl").is_ok()
        && system.find_program("tar").is_ok()
        && system.find_program("kcursorgen").is_ok()
        && system.find_program("xcursorgen").is_ok())
}

fn run(system: &System) -> SystemResult {
    match adwaita_cursor::install_latest(system)? {
        Some(version) => println!("Updated Adwaita SVG cursors to GNOME Shell {version}."),
        None => println!("Adwaita SVG cursors are already up to date."),
    }
    Ok(())
}

pub const ADWAITA_CURSOR: Update = Update {
    name: "cursor",
    sudo: false,
    title: "Adwaita SVG cursors",
    present,
    run,
};
