# InayOS Multi-Boot

This document describes `apps/multi-boot`, the window that restarts the computer once into another system. The `inayos` package installs it.

The window shows one card per system: each firmware boot entry that starts a file on a disk that is there, such as Windows or FreeBSD, and the previous InayOS that the boot guard keeps. A click on a card asks to confirm, and the second click restarts. The restart after that comes back to InayOS.

The firmware starts another system directly, through its `BootNext` variable, so nothing of InayOS takes part in that start. The previous InayOS starts through the one-time choice of systemd-boot.

With Secure Boot on, the firmware refuses a system that is signed with neither Microsoft's keys nor this computer's. For example, FreeBSD's loader must be signed with `sbctl sign -s <file>` first.

The window runs `inayos-multi-boot choose <system>` as root through `pkexec`. The polkit action `org.inayos.multi-boot.choose` allows it without a password to whoever sits at the computer. That command must keep refusing everything except the systems that the window shows.

The program loads the Wayland libraries at run time, so it is built for glibc, unlike the other programs of the package.
