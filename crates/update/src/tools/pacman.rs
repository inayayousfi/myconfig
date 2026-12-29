//! Arch's packages, and those of the AUR.
use xshell::cmd;

use crate::Update;

pub const PACMAN: Update = Update {
    name: "system",
    sudo: true,
    title: "System packages",
    present: |_| Ok(true),
    run: |system| {
        let sh = system.shell;
        // paru also updates the AUR packages.
        if system.find_program("paru").is_ok() {
            system.run_in_terminal(cmd!(sh, "paru -Syu --noconfirm"))
        } else {
            system.run_in_terminal(cmd!(sh, "sudo pacman -Syu --noconfirm"))
        }
    },
};
