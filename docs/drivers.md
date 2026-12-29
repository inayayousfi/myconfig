# Drivers

This document describes the `drivers` module of the InayOS desktop profile, `crates/modules/src/drivers.rs`, and the `inayos drivers` command.

The module installs the packages that this machine's hardware needs, and only those. It finds them from what the kernel saw, so the repository keeps no list of machines or devices.

## What it installs

- **Firmware.** With the kernel option `firmware_class.dyndbg=+p`, the kernel logs `Loading firmware from <path>` for each firmware file it loads. The InayOS USB stick boots with that option and with every firmware package, so its log names the files this machine uses. The module installs the package that holds each one. The kernel also always logs `Direct firmware load for <name> failed` when a driver asks for a file it does not find, such as for a device plugged in later; the module installs the package of the repositories that holds that file, which `pacman -F` finds after `pacman -Fy`. A file that no package holds is shown and left alone, because drivers also ask for optional files.
- **Software that no driver loads.** A short table in `rules` adds, by kind of hardware:
  - the microcode of the processor, `amd-ucode` or `intel-ucode`, from `vendor_id` in `/proc/cpuinfo`;
  - the Vulkan driver of the graphics driver in use, with its 32-bit build for 32-bit games: `vulkan-radeon` for `amdgpu`, and `vulkan-intel` with `intel-media-driver` for `i915` and `xe`;
  - for an NVIDIA graphics card, `nvidia-open` with `nvidia-utils` when NVIDIA's current driver supports the card, and `vulkan-nouveau` for the older cards, with their 32-bit builds. The PCI device id of the card tells which. With the signed kernel, the driver built for it replaces `nvidia-open`, as `docs/kernel.md` describes;
  - `vulkan-swrast`, which draws with the processor, when no graphics card has a rule, such as in a virtual machine;
  - `bluez`, with `bluetooth.service` enabled, when `/sys/class/bluetooth` has a controller;
  - `power-profiles-daemon`, for Plasma's power modes, when a power supply is a battery;
  - `fwupd` when the firmware lists updatable parts in `/sys/firmware/efi/esrt/entries`.

  A new kind of hardware needs a new rule; a new model of a known kind does not. Intel graphics older than `i915` have no rule yet.

The module reads the kernel log of the current boot from the journal, or from `dmesg` when the journal has none of it. Inside the installer's `arch-chroot`, the kernel is the stick's, so `dmesg` holds the lines of the stick's boot. The stick raises the log buffer to 4 MiB with `log_buf_len=4M`, so those lines stay in it.

The installed system boots without the debug option, so later runs see only the firmware that is missing.

Installing a firmware package rebuilds the initramfs, through mkinitcpio's pacman hook on `usr/lib/firmware/*`, so the graphics firmware is in it before the first boot.

## Record

The 32-bit drivers come from Arch's `multilib` repository, which the module turns on in `/etc/pacman.conf` as a recorded setting. The `games` module lists the same setting, so `remove` keeps the repository on while either module needs it.

The module knows its package names only when it runs, so it records each one as a `NamedPackageInstalled` change in `state.json`, whose format 4 added that kind. The "still needed?" check of `remove` reads them through `Module::named_packages`.

## Commands

- `inayos drivers check` runs the module's verify: it lists each needed package and why, and fails when one is missing.
- `inayos drivers install` runs its install.

Updates come with `pacman -Syu`, like every other package, except the NVIDIA driver of the signed kernel, which `inayos update` updates.

## Verify

`verify` fails when a needed package is not installed, or when the machine has Bluetooth and `bluetooth.service` is not enabled.

## Remove

`remove` uninstalls the packages that install added and disables `bluetooth.service` when install enabled it.
