//! A Bun that its own installer put in the home folder. A packaged Bun updates with the
//! system's packages.
use xshell::cmd;

use crate::Update;

pub const BUN: Update = Update {
    name: "bun",
    sudo: false,
    title: "Bun",
    present: |system| Ok(system.home.join(".bun/bin/bun").is_file()),
    run: |system| {
        let bun = system.home.join(".bun");
        let program = bun.join("bin/bun");
        system.run_in_terminal(cmd!(system.shell, "{program} upgrade").env("BUN_INSTALL", bun))
    },
};
