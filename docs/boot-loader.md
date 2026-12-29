# Boot loader

This document describes the `boot-loader` module of the InayOS desktop profile, `crates/modules/src/boot_loader.rs`, and its files in `dotfiles/assets/boot-loader`.

The machine starts InayOS with no menu and no key. When a changed system does not start, the system from before the change starts by itself.

## The start

The firmware starts systemd-boot from the EFI system partition, mounted at `/efi`. systemd-boot starts the first entry in `loader/entries`. The boot guard writes the entries, as `docs/boot-guard.md` describes: one for the current system, then one for the previous system. Their `sort-key` puts them before the entries of any other system on the partition.

systemd-boot reads only the EFI system partition. The guard copies there the kernels and initramfs images that the entries name.

There are two builds of systemd-boot. The machine has one of them:

- `EFI/systemd/systemd-bootx64.efi`, from the `systemd` package. `systemd-boot-update.service` replaces it when the package has a newer one.
- `EFI/cachyos-eac/systemd-bootx64.efi`, signed by CachyOS. The `kernel` module installs and updates it, as `docs/kernel.md` describes.

`loader/loader.conf` has no `default` line. systemd-boot starts the entry that `default` names even when that entry has no tries left, so a `default` line would stop the return to the previous system. Never add one.

## Tries

The guard gives a changed system two tries, in the file name of its entry, such as `inayos+2.conf`. systemd-boot takes one away before each start. Once the system works, `systemd-bless-boot` removes the count from the name. An entry with no tries left comes after every other entry.

A failed start uses up its try only when the machine restarts. Each way to fail leads to a restart:

- `reboot-on-error auto` in `loader.conf`: systemd-boot cannot load the kernel.
- the kernel option `panic=15`: the kernel crashes.
- the kernel option `systemd.crash_action=reboot`: systemd crashes.
- `inayos-restart-failed-start.service`: the system lands in emergency mode, in the initramfs or after it. The mkinitcpio hook `inayos-restart` puts the unit in the initramfs.
- `inayos-boot-guard-confirm.service` of the `boot-guard` module: no login screen comes up.

The two units act only while systemd-boot counts the tries of the start. A system that already worked, or that has no previous system to start instead, stays in emergency mode, where it can be repaired.

## Install

Only an installer-mode run puts systemd-boot, `loader.conf` and the firmware's `InayOS` boot entry in place. A running system without them keeps the boot manager it has: the module skips it with a note.

The firmware keeps its boot entries when a disk is erased. So an `InayOS` entry counts only when it starts this loader on this EFI system partition. The others go once the right one is there, except that of an InayOS on another disk that is there.

## Remove

`remove` refuses when the firmware has no other active entry that starts a file on a partition that is there, because nothing would start the machine.
