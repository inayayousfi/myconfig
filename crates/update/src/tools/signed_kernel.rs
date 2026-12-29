//! The kernel that CachyOS signs, with its NVIDIA driver and its systemd-boot. The system
//! update leaves them alone, because CachyOS's repository gives it nothing.
use inayos_system::{
    System, SystemResult, read_system_bytes,
    signed_kernel::{
        NO_ESP, NVIDIA_DRIVER, REPOSITORY_CONFIG, REPOSITORY_NAME, SIGNED_LOADER, UPDATED, esp,
        replace_loader, signed_loader,
    },
};
use xshell::cmd;

use crate::Update;

/// Only where the kernel module of `inayos-setup` set up the repository: a CachyOS system
/// updates its own kernel.
pub const SIGNED_KERNEL: Update = Update {
    name: "kernel",
    sudo: true,
    title: "Signed kernel",
    present: |system| {
        let kernel = UPDATED[0];
        Ok(system.succeeds(cmd!(system.shell, "pacman -Q {kernel}"))?
            && system.succeeds(cmd!(system.shell, "test -f {REPOSITORY_CONFIG}"))?)
    },
    run: update,
};

fn update(system: &System) -> SystemResult {
    let sh = system.shell;
    let mut targets = Vec::new();
    for name in UPDATED.into_iter().chain(NVIDIA_DRIVER) {
        if system.succeeds(cmd!(sh, "pacman -Qq {name}"))? {
            targets.push(format!("{REPOSITORY_NAME}/{name}"));
        }
    }
    system.run(cmd!(sh, "sudo pacman -S --needed --noconfirm {targets...}"))?;
    let Some(esp) = esp(system)? else {
        return Err(format!("{NO_ESP} was not found").into());
    };
    let path = esp.join(SIGNED_LOADER);
    let loader = signed_loader(system)?;
    let shown = path.to_str().ok_or("the boot loader's path is not UTF-8")?;
    if read_system_bytes(system, shown)?.as_deref() == Some(loader.as_slice()) {
        return Ok(());
    }
    replace_loader(system, &path, &loader)
}
