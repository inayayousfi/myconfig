//! The Proton versions that the game launchers share.
use inayos_system::proton::{proton, with_steam_recognized};
use xshell::cmd;

use crate::Update;

pub const PROTON: Update = Update {
    name: "proton",
    sudo: false,
    title: "Proton",
    present: |system| Ok(system.find_program("protonplus").is_ok() && proton(system).exists()),
    run: |system| {
        with_steam_recognized(system, || {
            system.run_in_terminal(cmd!(system.shell, "protonplus update steam-system"))
        })
    },
};
