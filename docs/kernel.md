# Kernel

This document describes the `kernel` module of the InayOS desktop profile, `crates/modules/src/kernel.rs`, and its file in `dotfiles/assets/kernel`.

The module chooses the kernel that the machine starts. Arch's `linux` comes with the base system, so a profile without the module has that one.

## The signed kernel

`Kernel::CachyosSigned` replaces `linux` with `linux-cachyos-eac`, the kernel that CachyOS signs for Easy Anti-Cheat. The anti-cheat asks the TPM which files started the machine, and accepts only CachyOS's.

It needs Secure Boot on, with CachyOS's certificate in the firmware's keys, which the `secure-boot` module enrolls. It also needs a TPM 2.0. Without them the kernel starts and the games that need the anti-cheat refuse to run. CachyOS's `eac-status` shows what is missing.

The kernel runs in lockdown mode, which has two effects:

- It does not hibernate. The `hibernation` module does nothing on it.
- It loads only modules that its build signed. A DKMS module does not load.

Only the InayOS installer puts the signed kernel in place, for its Gaming choice. A running system keeps the kernel it has, and the module skips it with a note.

An encrypted system keeps `linux`, because it starts from an image that the machine signs itself. The module skips it with a note.

CachyOS's signature must be the only one on the kernel and on its systemd-boot. Never sign either with `sbctl`, and never replace that systemd-boot with `bootctl install`.

## What comes from CachyOS

The packages from CachyOS are the kernel, its certificate and, for an NVIDIA card, the driver built for that kernel. The driver's module needs one exact version of `nvidia-utils`, so the three NVIDIA packages come from CachyOS together. The `drivers` module installs them.

`/etc/pacman.d/inayos-cachyos.conf` adds the `[cachyos]` repository. `/etc/pacman.conf` includes it last, so Arch's packages win. The repository takes no part in `pacman -Syu`, and `nvidia-utils` is ignored there. `inayos-update` updates these packages.

The package of the signed systemd-boot depends on one exact version of systemd, which Arch does not always have. The module downloads the package, checks its signature and takes only the signed file out of it. Never install that package.

## Remove

`remove` refuses while CachyOS's NVIDIA driver is installed: it needs the signed kernel, and an exact version of `nvidia-utils` that would block the updates of the system. `inayos-setup remove kernel drivers` removes both, and `inayos-setup install drivers` then installs Arch's driver.

`remove` installs `linux` and puts Arch's systemd-boot in the place of the signed one before it takes the signed files away. When the machine has its Secure Boot keys, it signs both. pacman never uninstalls the running kernel, so the signed kernel package stays until `remove` runs again after a restart. The guard starts the kernel that belongs to the systemd-boot in place.
