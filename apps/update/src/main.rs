//! `inayos-update`: updates everything on Arch, on a desktop or in WSL.
use std::process::ExitCode;

use inayos_update_core::{
    ADWAITA_CURSOR, ANTIGRAVITY, BUN_PACKAGES, CHROMIUM, CLAUDE_CODE, FLATPAK, PACMAN, PI, PROTON,
    SIGNED_KERNEL,
};

fn main() -> ExitCode {
    inayos_update_core::main(&[
        PACMAN,
        SIGNED_KERNEL,
        FLATPAK,
        BUN_PACKAGES,
        CLAUDE_CODE,
        PI,
        ANTIGRAVITY,
        CHROMIUM,
        PROTON,
        ADWAITA_CURSOR,
    ])
}
