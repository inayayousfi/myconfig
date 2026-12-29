//! `inayos-ubuntu-update`: updates everything on Ubuntu Devbox.
use std::process::ExitCode;

use inayos_update_core::{ANTIGRAVITY, APT, BUN, BUN_PACKAGES, CHROMIUM, CLAUDE_CODE, PI};

fn main() -> ExitCode {
    inayos_update_core::main(&[
        APT,
        BUN,
        BUN_PACKAGES,
        CLAUDE_CODE,
        PI,
        ANTIGRAVITY,
        CHROMIUM,
    ])
}
