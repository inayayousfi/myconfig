//! Flatpak apps.
use xshell::cmd;

use crate::Update;

pub const FLATPAK: Update = Update {
    name: "flatpak",
    sudo: false,
    title: "Flatpak apps",
    present: |system| Ok(system.find_program("flatpak").is_ok()),
    run: |system| {
        system.run_in_terminal(cmd!(system.shell, "flatpak update -y"))?;
        system.run_in_terminal(cmd!(system.shell, "flatpak uninstall --unused -y"))
    },
};
