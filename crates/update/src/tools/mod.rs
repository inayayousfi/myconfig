//! One file per tool that updates in its own way.
mod agents;
mod apt;
mod bun;
mod flatpak;
mod pacman;
mod proton;
mod signed_kernel;
mod winget;

pub use agents::{ANTIGRAVITY, BUN_PACKAGES, CHROMIUM, CLAUDE_CODE, PI};
pub use apt::APT;
pub use bun::BUN;
pub use flatpak::FLATPAK;
pub use pacman::PACMAN;
pub use proton::PROTON;
pub use signed_kernel::SIGNED_KERNEL;
pub use winget::WINGET;
