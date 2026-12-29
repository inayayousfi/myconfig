//! The parts of `dotfiles/` that modules deploy, embedded at build time.
//!
//! Each config package and each asset folder is its own static, so a binary keeps only
//! the ones that its modules reach. Folders that no module deploys are not embedded.
use typed_fs_rs::{EmbeddedDirectory, embed_dir};

embed_dir!(pub static AI = "../../dotfiles/ai");
embed_dir!(pub static GHOSTTY = "../../dotfiles/ghostty");
embed_dir!(pub static HANDY = "../../dotfiles/handy");
embed_dir!(pub static HERDR = "../../dotfiles/herdr");
embed_dir!(pub static KANATA = "../../dotfiles/kanata");
embed_dir!(pub static KANATA_KDE = "../../dotfiles/kanata-kde");
embed_dir!(pub static LAZYGIT = "../../dotfiles/lazygit");
embed_dir!(pub static NVIM = "../../dotfiles/nvim");
embed_dir!(pub static PHONE = "../../dotfiles/phone");
embed_dir!(pub static PIPEWIRE = "../../dotfiles/pipewire");
embed_dir!(pub static PLASMA = "../../dotfiles/plasma");
embed_dir!(pub static YAZI = "../../dotfiles/yazi");
embed_dir!(pub static ZSH = "../../dotfiles/zsh");

embed_dir!(pub static AGENT_CONFIG_ASSETS = "../../dotfiles/assets/agent-config");
embed_dir!(pub static BOOT_LOADER_ASSETS = "../../dotfiles/assets/boot-loader");
embed_dir!(pub static KERNEL_ASSETS = "../../dotfiles/assets/kernel");
embed_dir!(pub static BOOT_GUARD_ASSETS = "../../dotfiles/assets/boot-guard");
embed_dir!(pub static BOOT_RESCUE_ASSETS = "../../dotfiles/assets/boot-rescue");
embed_dir!(pub static BOOTVINE_ASSETS = "../../dotfiles/assets/bootvine");
embed_dir!(pub static ENCRYPTION_ASSETS = "../../dotfiles/assets/encryption");
embed_dir!(pub static HIBERNATION_ASSETS = "../../dotfiles/assets/hibernation");
embed_dir!(pub static KDE_PLASMA_ASSETS = "../../dotfiles/assets/kde-plasma");
embed_dir!(pub static MAINTENANCE_ASSETS = "../../dotfiles/assets/maintenance");
embed_dir!(pub static WALLPAPER_ASSETS = "../../dotfiles/assets/wallpapers");
embed_dir!(pub static SNAPSHOTS_ASSETS = "../../dotfiles/assets/snapshots");
embed_dir!(pub static SYSTEM_TUNING_ASSETS = "../../dotfiles/assets/system-tuning");
embed_dir!(pub static BATTERY_ASSETS = "../../dotfiles/assets/battery");
embed_dir!(pub static WAKE_SOURCES_ASSETS = "../../dotfiles/assets/wake-sources");
embed_dir!(pub static WINDOWS_ASSETS = "../../dotfiles/assets/windows");

/// The config packages that Linux modules stow, by package name. Paths in each package
/// are relative to the package folder.
pub static CONFIG_PACKAGES: [(&str, &(dyn EmbeddedDirectory + Sync)); 13] = [
    ("ai", &AI),
    ("ghostty", &GHOSTTY),
    ("handy", &HANDY),
    ("herdr", &HERDR),
    ("kanata", &KANATA),
    ("kanata-kde", &KANATA_KDE),
    ("lazygit", &LAZYGIT),
    ("nvim", &NVIM),
    ("phone", &PHONE),
    ("pipewire", &PIPEWIRE),
    ("plasma", &PLASMA),
    ("yazi", &YAZI),
    ("zsh", &ZSH),
];

/// The public key of the InayOS package repository, from `packaging/inayos-keyring`, with
/// which the inayos-repository module trusts the repository before its keyring package is
/// installed.
pub static INAYOS_KEY: &[u8] = include_bytes!("../../../packaging/inayos-keyring/inayos.gpg");
/// The `<fingerprint>:4:` lines of the keys that `INAYOS_KEY` holds.
pub static INAYOS_TRUSTED: &str = include_str!("../../../packaging/inayos-keyring/inayos-trusted");
