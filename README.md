# InayOS

> A modular configuration bank for building reproducible development environments across platforms.

This repository provides installers and dotfiles for the InayOS desktop on Arch Linux, Arch WSL, Ubuntu Devbox, and Windows Workstation. The InayOS desktop installs the complete development profile. Arch WSL installs the shell, terminal and agent tools. Ubuntu Devbox sets up a personal Ubuntu machine for coding and long-running agents.

## Quick Start

Each install script downloads the programs for your platform from the latest release, checks their SHA-256, installs them, and opens the screen of the setup program. On the screen, `space` ticks a module, `i` installs, `v` verifies, `r` removes and `q` quits.

### InayOS desktop, Arch WSL, and Ubuntu Devbox

Run this on Arch Linux with KDE Plasma installed, inside the Arch WSL distribution, or on Ubuntu:

```bash
curl -fsSL https://raw.githubusercontent.com/inayayousfi/myconfig/main/install.sh | bash
```

The script detects the platform and asks you to confirm it. To name it yourself, pass `arch`, `wsl`, or `ubuntu`:

```bash
curl -fsSL https://raw.githubusercontent.com/inayayousfi/myconfig/main/install.sh | bash -s -- arch
```

On the InayOS desktop, the programs come as the pacman package `inayos`. On Arch WSL and Ubuntu, they go to `~/.local/bin`.

The InayOS desktop profile requires KDE Plasma 6.7 through 6.x and applies Breeze Dark in the Lilas colors with a pink accent and a macOS-style layout: a top bar holding a KDE session menu, the global menu, tray and clock, and an application dock with a one-click Overview icon, on every display. It installs [Neovim](docs/neovim.md) as the editor and the [Herdr](docs/herdr.md) terminal workspace in Lilas. It installs Helium with the look chosen in its settings, and for mathematics TeX Live, Pandoc, the SymPy calculator (`math`), `qalc`, Lean through elan, and Okular as the PDF viewer. The session uses a US keyboard layout with the right Alt key as the Compose key. The boot shows [bootvine](https://codeberg.org/wvhulle/bootvine), which draws the systemd jobs still starting as a live tree on the console, and the profile passes `quiet` to the kernel. The [boot loader](docs/boot-loader.md) module starts the system with no menu, and the system from before an update when the new one does not start. The [kernel](docs/kernel.md) module installs the signed kernel that games with an anti-cheat need. The [system tuning](docs/system-tuning.md) module adds zram swap with zswap off, DNS through systemd-resolved, the swap and console kernel settings, a higher open-file limit and the `ntsync` module. It also installs Axidev OSK, Kanata with an independent KDE tray, and Handy offline dictation with either-side `Ctrl+Shift` push-to-talk. The [wake sources](docs/wake-sources.md) module leaves only keyboards, the power button and the lid able to wake the sleeping system. Log out and back in so new input-device group memberships apply, then restart the selected login manager or reboot to activate login-screen startup.

The Ubuntu Devbox profile installs the development runtimes, the command-line tools, [Neovim](docs/neovim.md), [herdr-core](docs/herdr.md), rootless Docker, Tailscale, and the coding agents. It leaves the machine's SSH configuration as it is. VSCodium and VS Code open folders on the machine over SSH with their remote SSH extensions.

When the GitHub CLI or Tailscale is logged out, the Linux installers offer to log in. If you decline, they print the command to run later: `gh auth login` or `sudo tailscale up`.

### Windows Workstation (PowerShell)

```powershell
irm https://raw.githubusercontent.com/inayayousfi/myconfig/main/install.ps1 | iex
```

On a Windows that never ran WSL, the first run turns WSL on, skips the modules that need it, and asks for a restart. Restart Windows, then run the installer again.

The programs go to `%LOCALAPPDATA%\inayos`, and that folder is added to your user `PATH`. The script also sets PowerShell's `ExecutionPolicy` to `RemoteSigned` for the current user when it is stricter, so the installed PowerShell profile can load.

The script makes these changes before any module runs, so `remove` leaves them in place, together with the programs. To undo them, delete the `inayos-windows-*.exe` files in `%LOCALAPPDATA%\inayos`, take that folder off your user `PATH` in the environment variable settings, and run `Set-ExecutionPolicy Undefined -Scope CurrentUser`.

### Commands

The setup and update programs are `inayos-setup` and `inayos-update` on the InayOS desktop. The setup program is `inayos-wsl-setup` in Arch WSL, `inayos-ubuntu-setup` on Ubuntu and `inayos-windows-setup` on Windows; the update program is `inayos-ubuntu-update` on Ubuntu and `inayos-windows-update` on Windows. A setup program with no arguments opens its screen:

```bash
inayos-setup install              # installs every module, then verifies each
inayos-setup install zsh ghostty  # installs only the named modules
inayos-setup verify               # checks every module without changing anything
inayos-setup remove zsh           # undoes what the zsh module changed
inayos-setup list                 # prints the module names
inayos-update                     # updates the system, then the coding agents and other programs outside its package manager;
                                  # on Windows it asks for administrator rights once
```

The same commands work through the install script, such as `curl -fsSL .../install.sh | bash -s -- arch install`. A run without a terminal needs a command, because it cannot show the screen.

On the InayOS desktop, these programs are there too:

| Program               | What it does                                                        |
| --------------------- | ------------------------------------------------------------------- |
| `inayos-news`         | shows the Arch news you have not read                               |
| `inayos-multi-boot`   | restarts once into another system                                   |
| `inayos-recovery-key` | makes an encrypted disk open by itself again, with the recovery key |

The USB stick has `inayos-installer-iso`, which installs the system, and `inayos-rollback`, which puts an installed system back to an earlier state.

Before changing anything, each module records what was there in `~/.local/state/inayos/state.json` (`%LOCALAPPDATA%\inayos\state\state.json` on Windows). `remove` uses that record to put files, settings and packages back.

### Machines that myconfig set up

myconfig is the earlier name of InayOS. On a machine that myconfig set up, its units, scripts, system files, KDE keys, APT sources and Windows startup shortcuts carry the name `myconfig`. An InayOS install adds its own copies next to them and leaves them in place. Kanata, Handy, the tray icons and AutoHotkey then run twice, the two libinput plugins double the pointer speed, and on Ubuntu Devbox `apt-get update` fails on the two sources of one repository.

The first InayOS run moves the record of everything installed under the earlier name into a group named `myconfig-leftovers`. Run this once on each system that myconfig set up, inside Arch WSL as well as on Windows, before the first InayOS install:

```bash
inayos-setup remove myconfig-leftovers
```

It disables and stops the earlier units, deletes or puts back the earlier files, and deletes the earlier KDE keys, VSCodium theme and startup shortcuts. It takes the `# BEGIN MYCONFIG REFIND` block out of `refind.conf`, and the `myconfig-picture-in-picture` rule out of the KWin rule list, and leaves the rest of both as it is.

It also deletes the links under earlier names that point into `~/dotfiles` at a file that is gone. The links under earlier names whose file is still in `~/dotfiles` go when the next install replaces that package. Packages, the other settings and the dock pins stay. Running it after an install, or a second time, is safe.

### Virtual Machine Testing

The [VM xtask](test/vm/README.md) builds the installers from the working tree and runs them in throwaway Ubuntu and Windows virtual machines, without a commit or release. The Ubuntu cycle passes on a real virtual machine, and every step of the Windows cycle has run on one. No guest runs the InayOS desktop profile.

## Features

- **Repeatable**: Safe to rerun; a module only changes what differs from its target state
- **Modular**: Each module installs, verifies and removes one concern, and you choose which ones run
- **Reversible**: `remove` restores the files, settings and packages recorded before install

## Requirements

Minimal requirements - the install script handles everything else:

**InayOS desktop, Arch WSL, and Ubuntu Devbox:**

- `curl` and `sha256sum` - for downloading and checking the programs
- Internet connection

**Windows:**

- Winget (pre-installed on Windows 10 1709+)
- Internet connection
