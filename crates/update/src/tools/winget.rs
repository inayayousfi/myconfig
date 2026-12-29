//! The programs that Winget knows on Windows.
use xshell::cmd;

use crate::Update;

// The exit codes of `winget upgrade -r` when no package has an update.
const NO_PACKAGE_FOUND: i32 = 0x8A15_0014_u32 as i32;
const NO_APPLICABLE_UPDATE: i32 = 0x8A15_002B_u32 as i32;

pub const WINGET: Update = Update {
    name: "system",
    sudo: false,
    title: "Windows programs",
    present: |_| Ok(true),
    run: |system| {
        let status = system.status_in_terminal(cmd!(
            system.shell,
            "winget upgrade -r --include-unknown --accept-package-agreements --accept-source-agreements"
        ))?;
        match status {
            Some(0 | NO_PACKAGE_FOUND | NO_APPLICABLE_UPDATE) => Ok(()),
            _ => Err("winget did not update every package; its output above names them".into()),
        }
    },
};
