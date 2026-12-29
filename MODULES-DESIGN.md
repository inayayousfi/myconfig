# Rust module design

This document describes how the InayOS programs are cut into crates, and the structure of the modules that the setup programs install.

Every module implements one shared `Module` trait, and there are no per-module traits. A module is one struct, used on every platform where it belongs. A difference between platforms or profiles is a field on that struct, set in the profile list, so reading a profile shows every difference. No module tests the platform or the profile at run time.

## Programs

Each program does one job, and its name says in which situation it runs. Arch is the default platform and is not named. A program that exists only for another platform names it, as `inayos-windows-setup` does. An option adjusts the job of its program. An option that would change the job is another program.

`apps/<name>` holds the program `inayos-<name>`. It reads the arguments and calls the library that does the job. It also passes the platform to that library, so a program carries only the code of its own platform.

## Crates

- `crates/system` runs commands, asks questions and holds the run mode. Every crate below builds on it.

- `crates/modules` contains the `Module` trait, `Context`, the recorded state, the runner, the `Platform` trait, and the modules of Linux. It does not depend on Clap or Ratatui.

- `crates/windows-modules` contains the Windows modules, the Windows settings and the Windows `Platform`. Only `apps/windows-setup` depends on it.

- `crates/interface` contains the command line (Clap) and the interactive screen (Ratatui) of the setup programs. It depends on `crates/modules`.

- `crates/update` contains what the update programs do. It does not depend on `crates/modules`, nor `crates/modules` on it.

- `crates/shared-desktop` moves the items of the shared Windows desktop, for `crates/windows-modules` and `apps/windows-update`.

- `crates/guard` contains the boot guard, `crates/news` the reading of the Arch news, and `crates/install-core` the installation from the USB stick and the rollback.

The setup programs, `apps/setup`, `apps/wsl-setup`, `apps/ubuntu-setup` and `apps/windows-setup`, contain only the profile list, the platform check, and one call to `inayos_interface::main`.

## The `Module` trait

There is one trait, shared by Linux and Windows. Every module implements every operation.

```rust
pub trait Module {
    /// Name used by the command line, the screen and the recorded state.
    fn name(&self) -> &'static str;

    /// The modules this one relies on. The runner skips the module when one of them
    /// failed or was skipped.
    fn needs(&self) -> &'static [Need];

    /// What the module needs on the machine. The "still needed?" check reads it.
    fn footprint(&self, ctx: &Context) -> Footprint;

    /// The pacman packages outside the catalog that the module needs, by name. The
    /// "still needed?" check reads them too. Empty by default.
    fn named_packages(&self, ctx: &Context) -> Vec<String>;

    fn install(&self, ctx: &Context) -> ModuleResult;
    fn verify(&self, ctx: &Context) -> ModuleResult;

    /// Steps that recorded changes cannot express, such as letting a package manager
    /// take out what it installed. The runner then undoes the recorded changes.
    fn remove(&self, ctx: &Context) -> ModuleResult;
}

pub struct Footprint {
    pub packages: Vec<Package>,
    pub settings: Vec<Setting>,
}

pub enum Need {
    Hard(&'static str),
    Soft(&'static str),
    EveryEarlier,
}
```

A need names another module that this one relies on, such as the module that installs a program it runs. A hard need is a module the profile must hold. A soft need matters only when the run includes that module. Every need comes earlier in the profile, and each app's tests check its profile with `runner::need_problems`.

That check cannot see a misspelled soft need, because a soft need may name a module that the profile lacks. A soft need therefore names its module through a constant of that module, such as `PlasmaVersion::NAME`, which the compiler checks.

`EveryEarlier` is a soft need on every module that comes earlier in the profile. The environment inventory uses it, because it describes what the earlier modules installed.

A check that must pass before anything changes the machine is a module that `base` needs. Every other module of that profile needs `base` or the check, directly or through other needs, so none of them runs when the check fails. The InayOS desktop profile checks the KDE Plasma version this way, and its tests check that every module waits for it.

Every package in a module's footprint needs a name in the package catalog on the package system of each profile that holds the module. Each app's tests check this with `unnamed_packages`.

## `Context`

`Context` has no `profile` field. A module is only in a profile when it belongs there, so there are no run-time "requires Arch" checks.

Modules never read stdin, open `/dev/tty`, or call xshell's `.run()`, `.read()` or `.output()` directly. They go through `Context`, so the same module works under the screen and under the plain command line, and every change is recorded:

```rust
impl Context<'_> {
    // Commands. Output goes to the screen's log panel or to the terminal.
    pub fn run(&self, cmd: xshell::Cmd) -> ModuleResult;
    pub fn run_with_input(&self, cmd: xshell::Cmd, input: &[u8]) -> ModuleResult;
    pub fn run_status(&self, cmd: xshell::Cmd) -> ModuleResult<Option<i32>>;
    pub fn read(&self, cmd: xshell::Cmd) -> ModuleResult<String>;
    pub fn read_unchecked(&self, cmd: xshell::Cmd) -> ModuleResult<(bool, String)>;
    pub fn succeeds(&self, cmd: xshell::Cmd) -> ModuleResult<bool>;

    // Interaction.
    pub fn confirm(&self, question: &str) -> Result<bool, Unanswered>;
    pub fn confirm_optional(&self, question: &str) -> bool;
    pub fn has_terminal(&self) -> bool;
    pub fn with_terminal(&self, cmd: std::process::Command) -> ModuleResult;
    pub fn run_in_terminal(&self, cmd: xshell::Cmd) -> ModuleResult;
    pub fn status_in_terminal(&self, cmd: xshell::Cmd) -> ModuleResult<Option<i32>>;
    pub fn note(&self, message: &str);

    // Recorded changes. Each one records the previous state before acting.
    pub fn install_packages(&self, packages: &[Package]) -> ModuleResult;
    pub fn install_named_packages(&self, names: &[String]) -> ModuleResult;
    pub fn uninstall_packages(&self, packages: &[Package]) -> ModuleResult;
    pub fn set(&self, setting: Setting, value: &str) -> ModuleResult;
    pub fn add(&self, setting: Setting) -> ModuleResult;
    pub fn unset(&self, setting: Setting) -> ModuleResult;
    pub fn write_file(&self, path: &Path, contents: &[u8], executable: bool) -> ModuleResult;
    pub fn write_system_file(&self, path: &Path, contents: &[u8], mode: &str) -> ModuleResult;
    pub fn link(&self, path: &Path, target: &Path) -> ModuleResult;
    pub fn delete(&self, path: &Path) -> ModuleResult;
    pub fn delete_system_file(&self, path: &Path) -> ModuleResult;
    pub fn enable_service(&self, unit: &str, scope: ServiceScope) -> ModuleResult;
    pub fn disable_service(&self, unit: &str, scope: ServiceScope) -> ModuleResult;
    pub fn deploy_config(&self, package: &str) -> ModuleResult;

    // The running system. In installer mode these report a deferred or inactive result.
    pub fn service_state(&self, unit: &str, scope: ServiceScope) -> ModuleResult<ServiceState>;
    pub fn service_active(&self, unit: &str, scope: ServiceScope) -> ModuleResult<bool>;
    pub fn require_active(&self, unit: &str, scope: ServiceScope) -> ModuleResult<Applied>;
    pub fn start_service(&self, unit: &str, scope: ServiceScope) -> ModuleResult<Applied>;
    pub fn restart_service(&self, unit: &str, scope: ServiceScope) -> ModuleResult<Applied>;
    pub fn stop_service(&self, unit: &str, scope: ServiceScope) -> ModuleResult;
    pub fn reload_user_manager(&self) -> ModuleResult;
    pub fn user_manager_has_group(&self, group: &str) -> ModuleResult<bool>;
    pub fn graphical_session(&self) -> ModuleResult<bool>;
    pub fn lingering(&self, user: &str) -> ModuleResult<bool>;
    pub fn systemd_manages_services(&self) -> bool;
    pub fn on_running_system(&self, step: &str, action: impl FnOnce() -> ModuleResult) -> ModuleResult<Applied>;
    pub fn on_new_system(&self, action: impl FnOnce() -> ModuleResult) -> ModuleResult;
    pub fn missing_part(&self, missing: &str, skipped: &str) -> ModuleResult;
    pub fn run_with_session_bus(&self, cmd: xshell::Cmd) -> ModuleResult;

    // Changes that a program makes by itself, recorded around the call.
    pub fn record_path(&self, path: &Path) -> ModuleResult;
    pub fn record_system_path(&self, path: &Path) -> ModuleResult;
    pub fn record_setting(&self, setting: Setting) -> ModuleResult;
    pub fn record_setting_previous(&self, setting: Setting, previous: Option<String>) -> ModuleResult;
    pub fn created(&self, path: &Path, system: bool) -> ModuleResult;
    pub fn created_directory(&self, path: &Path, system: bool) -> ModuleResult;
    pub fn created_user_data(&self, path: &Path) -> ModuleResult;
    pub fn record_service(&self, unit: &str, scope: ServiceScope) -> ModuleResult<bool>;
    pub fn record_undo_command(&self, program: &Path, args: &[&str]) -> ModuleResult;
    pub fn disable_service_previous(&self, unit: &str, scope: ServiceScope, before: ServiceState) -> ModuleResult;

    // A module that asks before installing.
    pub fn record_declined(&self) -> ModuleResult;
    pub fn record_accepted(&self) -> ModuleResult;
    pub fn declined(&self) -> bool;
}
```

`Interaction` is implemented in `crates/interface` by the screen and by the command line. Installer mode has a third implementation, which prints like the command line and answers questions from a file.

`with_terminal` is for programs that talk to the terminal directly, such as the GitHub CLI and Tailscale logins. Everything else uses `run` or `confirm`.

A module that asks before installing calls `confirm` at the start of `install`. On a no, it records the decline with `record_declined`, and its `verify` passes while `declined` is true. The next install asks again, and a yes marks the decline undone with `record_accepted`.

When nobody can answer, `confirm` returns the `Unanswered` error. The runner skips a module whose install returns that error unchanged. A module whose install fails for another reason after an unanswered question is reported as failed, with its error. A module that knows before asking that nobody can answer, such as one that needs a terminal, returns `Unanswered` itself, and the runner skips it too. A question after the install itself, whose missing answer the module takes as a no, goes through `confirm_optional`, and the runner never skips a module for it.

A test checks that no module calls `.run()`, `.read()` or `.output()` on a command, reads stdin, or opens `/dev/tty`. Another test checks that no module runs a `systemctl` command that acts on the running service manager, such as `start`, `restart`, `daemon-reload`, `is-active` or `show`, or any `loginctl` command. Those go through the methods for the running system.

## Run modes

A run has one of two modes, which the interface sets with `Context::with_run_mode`. Like a profile difference, the mode is not something a module tests: the `Context` methods for the running system answer for it.

- **Live** is the default. Changes take effect on the running system: services start, and the running desktop reloads its settings.

- **Installer** runs inside a never-booted system, as the new user, through `arch-chroot -S -u <user> /mnt`, as `inayos-setup install --installer-mode` with `SYSTEMD_OFFLINE=1`. That system has no service manager, login manager or session bus of its own, and the system around the chroot is the installer's. Installer mode therefore only installs packages, writes files and enables services, and the installed system starts everything when it boots. The installer verifies in the same mode with `inayos-setup verify --installer-mode`.

In installer mode:

- Every command gets `SYSTEMD_OFFLINE=1`, so `systemctl enable`, `disable` and `is-enabled` work on the unit files without a running manager.
- A `sudo` command also gets `--preserve-env=SYSTEMD_OFFLINE`, because sudo resets the environment. sudo accepts it only when the sudoers rule allows every command or carries the `SETENV` tag.
- `enable_service` enables without starting, as it does in both modes, and `disable_service` disables without stopping.
- `start_service` and `restart_service` only check that the service is enabled, and return `Applied::Deferred`. `stop_service` and `reload_user_manager` do nothing.
- `service_active` and `graphical_session` report that nothing runs. `user_manager_has_group` reports yes, because the user manager starts at the first login, after the run added the groups. `lingering` reads the login manager's file instead of asking it.
- `require_active`, which `verify` uses, checks that the service is enabled instead of running. A module whose further checks need the running service skips them when it returns `Applied::Deferred`.
- `systemd_manages_services` is true, because the installed system boots with systemd.
- `on_running_system` skips steps that act on the running system, such as loading a kernel module or reconfiguring the running KWin, and returns `Applied::Deferred`. The installed system does the same from its files when it starts.
- `on_new_system` runs steps that only the system being built needs, because a running system got that part from its own installer, such as installing systemd-boot onto the EFI system partition. In live mode these steps do not run.
- `missing_part`, which a module calls when a part of the system it builds on is missing, such as the EFI system partition, fails. In live mode it notes the step that the module skips, and the module goes on.
- `run_with_session_bus` runs the command under its own `dbus-run-session`, with the user's configuration folder, because `gsettings set` saves nothing without a session bus.
- Questions are answered from the installer's answers file, and nobody can answer the others. sudo must work without a password and keep `SYSTEMD_OFFLINE`, and the run checks both before it starts.
- The interface reads the user name and home folder from the passwd entry of the running user id, and sets `HOME`, `USER` and `LOGNAME` from it for every command, because `arch-chroot -u` clears the environment.

## Settings

A `Setting` names one value outside the module's own files, such as a KDE key, a Git option, a group membership or a Windows registry value. The `Setting` enum in `crates/modules/src/setting/mod.rs` lists every kind.

Each kind lives in its own file under `crates/modules/src/setting/` and implements the private `Kind` trait, which describes, reads, writes and deletes the value. The variant names and fields are the serde names that `state.json` stores, so they never change.

When the program keeps a stored value apart from its default, the kind reads the stored value and returns `None` when nothing is stored. `remove` can then delete the value instead of storing the default.

A value that always exists, such as a login shell, reads its current value and never returns `None`. The current Docker context counts as one: `docker context show` reports `default` when nothing was chosen, and deleting the setting switches back to `default`.

Some kinds only exist or not, such as a group membership. Modules add them with `add`, which takes no value, and `set` refuses them.

A kind whose program changes more KDE keys than its value, such as a KDE theme tool, names the KDE configuration files that the program writes. `set` reads those files before the program runs. Afterwards it records each key that the program changed as its own KDE key setting, with its value from before. This recording follows its change, because which keys the program changes is known only after it runs. A failed record does not stop the others from being recorded. `remove` then puts back only those keys, and keys written later by the person or another module stay.

## Recorded state

Before changing anything, a module records what was there. The state lives in one JSON file, written with serde:

- Linux: `$XDG_STATE_HOME/inayos/state.json`, which defaults to `~/.local/state/inayos/state.json`.
- Windows: `%LOCALAPPDATA%\inayos\state\state.json`.

```json
{
  "format": 3,
  "written_by": "0.1.0",
  "snapshots": [
    {
      "id": 1,
      "action": "install",
      "started": 1790000000,
      "modules": {
        "zsh": [
          { "package_installed": "Zsh" },
          { "created": { "path": "/home/me/.oh-my-zsh", "system": false } },
          { "setting": { "setting": { "LoginShell": { "user": "me" } }, "previous": "/bin/bash" } }
        ],
        "windows-terminal": [
          { "file": { "path": "C:\\...\\settings.json", "system": false, "previous": "<base64>" } }
        ]
      }
    }
  ]
}
```

- **Versions.** `format` is the state format number and `written_by` is the InayOS version that wrote the file. A newer InayOS migrates an older format. An older InayOS refuses a newer format instead of guessing.

- **Earlier name.** myconfig, the earlier name of InayOS, kept the state in a `myconfig` folder in the same place, in format 1. When only that folder holds a `state.json`, InayOS moves its entries into the `inayos` folder before reading them, and the migration to format 2 points the paths recorded inside it to the new folder.

- **Leftovers of the earlier name.** myconfig installed units, scripts, system files, KDE keys and shortcuts under names that contain `myconfig`, and InayOS installs the same things under its own names. The migration to format 3 moves every pending record that installed something under such a name into the `myconfig-leftovers` group, which no module owns. It adds one snapshot of action `migrate`, which marks each moved record undone under its module and lists the moved records under the group. `crates/modules/src/leftovers.rs` holds the rule: a recorded path, unit or setting identity counts when one of its parts joins `myconfig` to other text with `-` or `.`, and a repository address does not count. `leftovers::companions` adds the records for earlier names that no record names itself: the links that Stow made under the earlier names in each stowed config package, the block that myconfig marked in `refind.conf`, and the entry of each earlier KWin rule in KWin's rule list.

- **One snapshot per run.** Each install or remove run adds a snapshot listing what it changed. A module's change to a setting or file is recorded only the first time that module touches it in a run, so each module's record holds the value from before its own change.

- **File copies.** When `write_file` replaces a file, the previous contents go into the snapshot, encoded in base64. No backup file is left next to the replaced file.

- **Paru.** The first AUR package needs paru. paru cannot install itself, so makepkg builds the AUR's `paru-bin`, which packages paru's official release binary instead of compiling it, and pacman installs the result. It is recorded under the module that needed it, so removing that module uninstalls paru too.

- **APT repositories.** The package catalog names the vendor APT repository of a package that Ubuntu does not carry, or carries only in old versions. `install_packages` adds that repository's key and source file with recorded writes for every requested package that names one, even when the package is already installed. APT then installs the package, which moves a copy from Ubuntu's archive to the vendor version. `remove` deletes the repository, but it does not move the package back.

- **Declines.** A module that asks before installing records a decline when the person says no. A decline has nothing to undo.

- **Packages.** `install_packages` records only the packages that were missing, each one before it installs them, so a failed install leaves a record of every package it may have installed. A package that was already there is never uninstalled by `remove`. `uninstall_packages` records the packages it removes in the same way, so `remove` can reinstall them. `install_named_packages` does the same for pacman packages outside the catalog, whose names a module finds at run time, such as the firmware packages of `drivers`; the module lists them in `Module::named_packages` for the "still needed?" check.

- **Atomic updates.** The runner writes the whole file to a temporary file in the same directory, flushes it to disk, then renames it over `state.json`. A crash leaves either the old file or the new one, never half of each. A lock file stops two runs from writing at the same time.

## Package systems

`crates/modules/src/package_manager/` holds one implementation of the `PackageManager` trait per package system: pacman with paru for AUR packages, APT, and Winget. Each one refreshes the package database, reports whether a package is installed, installs and uninstalls packages, lists the installed packages that depend on one, names the running kernel package, and uninstalls packages built from this repository. `Context` and the runner reach the profile's package system through `Context::packages`.

Uninstalling a package also removes the dependencies that only it needed, and its configuration files. pacman does both with `-Rs`, keeping a configuration file the person edited as a `.pacsave` copy. When `remove` reinstalls a pacman package, it moves those copies back. APT purges the package, then purges the packages that this made unneeded, and keeps the packages that were already unneeded before. A package counts as unneeded when no installed package depends on it, recommends it or suggests it.

paru deletes the packages that it installed only to build an AUR package once the build ends.

## Options live in struct fields

Arguments that differ between modules are not part of the trait. They are fields on the module struct, set by the app when it builds the profile. A difference between platforms is therefore always visible in the profile list.

```rust
pub struct Zsh {
    pub set_login_shell: bool,
}

impl Module for Zsh {
    fn name(&self) -> &'static str { "zsh" }

    fn install(&self, ctx: &Context) -> ModuleResult {
        ctx.install_packages(&[Package::Zsh])?;
        // oh-my-zsh, plugins ...
        if self.set_login_shell {
            ctx.set(Setting::LoginShell { user }, &zsh)?;
        }
        ctx.deploy_config("zsh")
    }
    // footprint, verify, remove ...
}
```

A function that belongs to only one module is an ordinary method on that struct. A function moves into the trait only when the runner or the interface must call it on every module.

## File layout

There is one file per concept, with no `linux/` or `windows/` folders.

When a concept has a single implementation, it is one file:

```
crates/modules/src/zsh.rs
crates/modules/src/kanata.rs
crates/modules/src/battery.rs
```

When a concept works differently on different systems, it becomes a folder. The shared options go in `mod.rs`, and each implementation goes in its own file, named after its mechanism rather than its platform. An implementation that only Windows uses goes to `crates/windows-modules`, under the same rules. For example:

```
crates/modules/src/package_manager/mod.rs      the shared operations
crates/modules/src/package_manager/pacman.rs   pacman and paru
crates/modules/src/package_manager/apt.rs      APT
```

Each implementation's `install` is one straight procedure with no branch on the platform.

## Each module owns its config files

There is no central Dotfiles module. Each module deploys and removes its own config package from `dotfiles/<package>/` with `ctx.deploy_config`:

- On Linux, `deploy_config` stages the package into `~/dotfiles/<package>` and links it into `$HOME` with GNU Stow. A file in the way is copied into the snapshot, then removed so Stow can link. `remove` unstows the package and puts the recorded files back.

- A deploy is recorded once until its module is removed. `remove` therefore unstows the package only after undoing the module's later changes, such as a service whose unit file the package holds.

- On Linux, programs write through the links into `~/dotfiles/<package>`. When `deploy_config` replaces that folder, and when `remove` undoes the deploy, a folder that holds exactly the package's embedded files is deleted. A folder with a changed, missing or added file moves into a new `~/dotfiles.backup.<time>` folder instead, so the programs' files stay. The comparison uses the files embedded in the running binary, so a package that a newer binary changed is also backed up.

- On Windows, a module copies the embedded files into their destination with `ctx.write_file`, so the previous files are recorded.

`crates/embedded-dotfiles` embeds each deployed package and asset folder as its own static, so a binary keeps only the folders that its modules reach. `deploy_config` finds a package by name in its `CONFIG_PACKAGES` list, which every Linux binary therefore carries whole: the folders that two packages share are computed from all of them.

## Profiles are lists

Each app's `main.rs` holds the profile: a static list of modules in run order, each built with its options. After its platform check, it passes that list to `inayos_interface::main` with the profile title and the package system.

On Windows, each Winget package group is its own module, so you choose groups on the screen. A module that relies on one of those groups names it as a need.

## The runner

The runner is shared code in `crates/modules`. It is the only code that loops over modules. The command line and the screen both call it.

- `install(ctx, profile, modules)` runs `install` and then `verify` on each module, in profile order. A module that fails does not stop the run. A module whose need failed or was skipped is skipped. A module whose `install` returns the `Unanswered` error is skipped too, with the question in the report. A hard need that the run leaves out must pass its `verify`, or the module is skipped too. A soft need that the run leaves out is fine. Installing a module leaves the versions of the other packages alone: only `inayos-update` updates the system. The exception is an Arch system that never read its package lists, which is updated before the first module. When that preparation fails, every module whose `changes_packages` is true is skipped, because installing packages after a failed `pacman -Syu` would leave a partly upgraded system. `changes_packages` is true when the footprint lists packages, and a module that installs a package missing from the catalog overrides it. At the end, `install` reports the failed modules and the skipped modules apart, and the screen marks each skipped module `skipped`. When nothing failed and every skip comes from an unanswered question, the command line exits with code 3, as `remove` does.

- A module whose `verify` passes because its install was declined is reported as declined, and the screen marks it `declined`.

- `verify(ctx, modules)` runs only `verify` on each module.

- `remove(ctx, profile, modules, force)` removes the given modules, as described below.

- `remove_with_leftovers(ctx, profile, modules, force)` removes the given modules, then undoes the `myconfig-leftovers` group in the same way. The group has no module, so it has no steps of its own.

## Command line

Clap parses the arguments. Every setup program has the same commands:

```
<app>                      opens the screen
<app> install [module...]  installs all modules, or only the named ones, then verifies each
<app> verify [module...]   verifies all modules, or only the named ones
<app> remove <module...>   removes the named modules
<app> remove myconfig-leftovers
                           undoes what myconfig installed under its own names
<app> remove --force <module...>
                           also removes packages and settings that are still needed elsewhere
<app> list                 prints the module names in profile order
```

`<app> install --installer-mode [--answers <file>]` runs the install in installer mode, and `<app> verify --installer-mode` verifies in that mode. These options are hidden from `--help`, because only the InayOS installer passes them. The answers file is a JSON object that maps each question's exact text to `true` or `false`.

An elevated step that a setup program starts by itself is a program of its own, installed beside it: `inayos-windows-shared-desktop` moves the shared desktop items as administrator.

## Updates

An update program lists its updates in the order they run, from `crates/update`. Each `Update` updates the system's packages, or one tool that those packages leave out, and says whether this machine has it, whoever installed it. A failed update does not stop the others, and the program reports every failure. An update records nothing, so removing a module still undoes its install. With `--choose`, the program shows the list first, to tick the updates to run.

## The screen

Ratatui draws one screen. All four setup programs use it, and running one with no arguments opens it.

```
┌ InayOS: InayOS desktop ──────────┐
│ [x] base            installed    │
│ [x] zsh             installed    │
│ [ ] ghostty         missing      │
│ [x] kanata          broken       │
└──────────────────────────────────┘
 space toggle  i install  v verify
 r remove  q quit
```

- Every module in the profile is listed and checked by default. Space toggles the module under the cursor.

- `i`, `v` and `r` run install, verify or remove on the checked modules.

- The status column stays empty until you press `v`. The screen does not run `verify` when it opens, so it opens instantly and never asks for a password before it appears.

## Running inside the screen

The run stays inside the screen:

- **Permission.** On Linux, before the first action, a pop-up asks for the sudo password and passes it to `sudo -S -v`. A background thread then keeps the permission alive with `sudo -n true` every 60 seconds. Every later `sudo` runs without asking. On Windows, permission comes from the system's own elevation dialog, so there is no pop-up.

- **Output.** Commands started through `ctx.run` stream their output into a log panel below the module list.

- **Questions.** `ctx.confirm` shows a yes or no pop-up.

- **Whole-terminal programs.** `ctx.with_terminal` leaves the screen, runs the program in the normal terminal, then redraws the screen.

The runner works on a separate thread from the screen, and the two exchange output and questions through channels.

## Removing a module

`remove` handles one module at a time, in reverse profile order, so a module goes before the modules it needs:

1. It runs the module's own `remove` steps, such as `bun remove --global` for the Bun packages that install added.

2. It undoes every change recorded for that module since its last removal, newest first. Install enables services last and installs packages first, so this order disables services first and uninstalls packages last.

Each kind of change undoes itself through `Change::undo`, next to its definition in `crates/modules/src/state.rs`. A question that an undo raises goes back to the runner, which knows the other modules and whether `--force` was given. The runner keeps the order and records what became of each change.

Undoing each kind of change:

- **A setting** gets its recorded previous value back, or is deleted if it did not exist before.
- **A replaced file** gets its recorded previous contents back. A file that did not exist before is deleted.
- **A created path** is deleted.
- **A service** goes back to its recorded enabled state. When its unit file is already gone, the links that enabled it are removed.
- **A disabled service** is enabled and started again when it was enabled or active before.
- **A decline** has nothing to undo.
- **A recorded undo command** runs, without a check of the current state. It undoes a change that a program made by itself and that only another command can undo.
- **The earlier-name links of a config package** that point into `~/dotfiles/<package>` at a missing file are deleted. Files, live links and links that point elsewhere stay.
- **A marked block** in a root-owned file loses the lines from its first marker to its last, and the empty line before them. The rest of the file stays byte for byte, and a file without the block is not written.
- **A deployed config package** is unstowed on Linux. Its deployed folder is deleted, or moved into a backup folder when it differs from the embedded package.
- **A package that install added** is uninstalled after the check below.
- **A package that install uninstalled** is reinstalled after a confirmation.
- **A package built from this repository** is uninstalled.

**One-way changes.** Each of these runs only after a confirmation pop-up: reinstalling packages that install uninstalled, moving shared desktop items back, unregistering the Arch WSL distribution, and deleting `~/environment.md`, which agents edit after install.

**The running kernel** is never uninstalled. `remove` reports it and keeps the change recorded under its module, so a later `remove` tries again.

**Still needed?** Before undoing a package or a setting, `remove` checks whether something else needs it:

- On every system, whether another installed module in the profile lists it in its `footprint`. A module counts as installed while it has recorded changes that were not undone. Packages compare by the name the package system uses, so two catalog entries that share one name count as one package. This catches needs the package manager does not know about. For example, the zsh plugins need `git`, but the `zsh` package does not depend on it.

- On Linux, for packages only, whether pacman or APT reports another installed package that depends on it. Winget has no reliable query for this, so Windows uses only the first check.

- Always for `sudo` and `stow`, which `remove` itself runs: uninstalling them first would break every later undo.

If something still needs it, `remove` shows who and asks whether to remove it anyway. Installed packages that depend on a package go with it on a yes, and the question names them. On a no, the first module that needs it takes over the recorded change, so removing that module later undoes it. When only packages or `remove` itself need it, the change stays recorded under its module, and a later `remove` asks again.

**Questions nobody can answer.** `--force` answers yes to the "still needed?" questions only. The one-way confirmations are always asked. When no one can answer (no terminal, such as a script or a test), `remove` keeps that change recorded under its module, writes the reason to stderr, and exits with code 3 once it has finished.

**Failure.** If any step fails, `remove` stops at that step. It reports what it removed and what is still in place, and it moves on to no other module. The changes it did undo are recorded, so running `remove` again continues where it stopped.
