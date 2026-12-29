//! Ubuntu's packages.
use xshell::cmd;

use crate::Update;

pub const APT: Update = Update {
    name: "system",
    sudo: true,
    title: "System packages",
    present: |_| Ok(true),
    run: |system| {
        let sh = system.shell;
        system.run_in_terminal(cmd!(sh, "sudo apt-get update"))?;
        // Like `apt upgrade`, and unlike plain `apt-get upgrade`, this installs the new
        // dependencies that an update needs, such as those of a kernel.
        system.run_in_terminal(cmd!(sh, "sudo apt-get upgrade --with-new-pkgs -y"))?;
        system.run_in_terminal(cmd!(sh, "sudo apt-get autoremove -y"))?;
        system.run_in_terminal(cmd!(sh, "sudo apt-get autoclean"))
    },
};
