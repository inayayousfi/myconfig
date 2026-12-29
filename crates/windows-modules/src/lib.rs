//! What `inayos-windows-setup` installs, and how it reads and changes Windows.
mod agent_config;
mod arch_wsl;
mod autohotkey;
mod llvm_path;
mod oh_my_posh;
mod oh_my_posh_font;
mod package_group;
mod platform;
mod plex_serif_font;
mod powershell_profile;
mod registry_tweaks;
mod setting;
mod shared_desktop;
mod startup;
mod taskbar_auto_hide;
#[cfg(all(test, unix))]
mod tests;
mod windows_editor;
mod windows_terminal;
mod winget;

pub use agent_config::AgentConfigCopied;
pub use arch_wsl::ArchWsl;
pub use autohotkey::AutoHotkey;
pub use llvm_path::LlvmPath;
pub use oh_my_posh::OhMyPosh;
pub use oh_my_posh_font::OhMyPoshFont;
pub use package_group::PackageGroup;
pub use platform::Windows;
pub use plex_serif_font::PlexSerifFont;
pub use powershell_profile::PowerShellProfile;
pub use registry_tweaks::RegistryTweaks;
pub use shared_desktop::SharedDesktop;
pub use taskbar_auto_hide::TaskbarAutoHide;
pub use windows_editor::WindowsEditor;
pub use windows_terminal::WindowsTerminal;
