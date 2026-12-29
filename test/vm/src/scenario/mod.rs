//! The scenarios of the InayOS installer. Most boot the USB stick image with a new blank
//! target disk and a seed disc, drives the live system over SSH as root, installs, powers off,
//! boots the installed disk without the stick, and checks the result over SSH as the new user
//! and through QMP screenshots. The Basics scenarios run `inayos-installer-iso --answers` with an
//! answers file; `gui-install` goes through the installer's screens with QMP key presses.
//! The boot chain scenarios check Secure Boot and the boot guard: `secure-boot` installs with
//! Secure Boot on, and `broken-kernel` and `broken-start` start from the installed disk that
//! the last passed `blank-disk` run kept, instead of installing again. The encryption scenarios check the TPM
//! unlock, the recovery key, hibernation and the hibernation lock: `encrypted` installs with
//! Secure Boot and encryption on and keeps its disk, which `tpm-wiped`, `hibernate-encrypted`
//! and `firmware-db-update` start from; `hibernate` and `hibernated-disk` start from the plain
//! kept disk. The Windows scenarios start from a throwaway layer over the clean Windows image
//! and boot it with the Windows guest's hardware: `beside-windows` installs beside Windows and
//! starts Windows once through its firmware boot entry, and `bitlocker-on` and
//! `fast-startup-on` check that the installer refuses a Windows that cannot be shrunk. The
//! maintenance scenarios start from the plain kept disk: `pacman-update` and `arch-news` build
//! the `inayos` package from the working tree into a signed test repository that the host
//! serves, and `snapshot-cleanup` checks snapper's number cleanup. `rollback` and
//! `rollback-encrypted` roll the kept disks back to a snapshot from the USB stick.
//!
//! A scenario runs on its own layer. A passed scenario copies its screenshots to its
//! `last-pass` folder and deletes the layer. A failed one keeps the layer, with its logs,
//! screenshots, answers files and last screen, as the failed layer of that scenario until its
//! next run.

mod answers_file;
mod boot_chain;
mod boot_checks;
mod checks;
mod encryption;
mod encryption_checks;
mod file_server;
mod gui;
mod installed;
mod maintenance;
mod maintenance_checks;
mod rollback;
mod suspend;
mod test_repository;
mod windows;
mod windows_checks;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use answers_file::{BootAnswers, BootChoice, DiskChoice};
use installed::Kept;

use crate::binary::{self, Binary, BinaryError};
use crate::disk::{self, DiskError};
use crate::host::{self, HostError};
use crate::lock::{LockError, VmLock};
use crate::machine::{Machine, Media, SSH_PORT, Sockets};
use crate::os::Boot;
use crate::os::{GUEST_PASSWORD, GUEST_USER, Os};
use crate::paths::{Layer, Paths, PathsError};
use crate::qmp::QmpError;
use crate::seed::{self, SeedError, SeedFile};
use crate::ssh::{Guest, SshError, SshKey};
use crate::vm::{Vm, VmError};

/// The guests of the scenarios are Arch guests: 8 GiB of memory and virtio devices. Their
/// firmware is UEFI without Secure Boot unless the scenario chooses another.
const OS: Os = Os::Arch;
const TARGET_DISK_SIZE: &str = "80G";
const DEVICE: &str = "/dev/vda";
/// The Btrfs system size. The default of 150 GiB does not fit the 80 GB target disk.
const SYSTEM_SIZE_GIB: u32 = 40;
/// The system size of the shrink scenario, which leaves the old system room on its partition.
const SHRINK_SIZE_GIB: u32 = 30;
/// cloud-init on the live system looks for a NoCloud seed on a disc with this label.
const SEED_LABEL: &str = "CIDATA";
const LIVE_USER_DATA: &str = include_str!("../../scenario/live-user-data");
const LAPTOP_DISK_SCRIPT: &str = include_str!("../../scenario/laptop-disk.sh");
const WIFI_ACCESS_POINT_SCRIPT: &str = include_str!("../../scenario/wifi-ap.sh");
const PANELS_SCRIPT: &str = include_str!("../../scenario/panels.js");
/// How long Plasma may take to give a plugged display its panels, or to drop an unplugged one.
const DISPLAY_TIMEOUT: Duration = Duration::from_secs(2 * 60);
/// How long the displays scenario waits after an unplug, so a crash that follows it shows.
const UNPLUG_SETTLE: Duration = Duration::from_secs(30);
/// The Wi-Fi network that the wifi scenario serves and joins.
const WIFI_SSID: &str = "inayos-test";
const WIFI_PASSPHRASE: &str = "inayos-test-passphrase";
/// How long NetworkManager may take to join the Wi-Fi network.
const WIFI_TIMEOUT: Duration = Duration::from_secs(2 * 60);
/// The installer reads its answers here on the live system.
const LIVE_ANSWERS: &str = "/root/inayos-answers.toml";
const LIVE_LOG: &str = "/var/log/inayos-installer.log";
const LIVE_CHECKSUMS: &str = "/root/home-checksums.txt";
const LIVE_EFI_UUID: &str = "/root/efi-uuid.txt";
const LIVE_EFI_CHECKSUMS: &str = "/root/efi-checksums.txt";
/// The uid and gid of the user on the disk like the laptop's. A new system never picks them by
/// itself, so the shrink checks see whether the installer gave the new user the kept owner.
const OLD_USER_ID: u32 = 1234;
const MARKER: &str = "inayos-marker";
const MARKER_TEXT: &str = "kept across the reinstall";

const SSH_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const POWER_OFF_TIMEOUT: Duration = Duration::from_secs(3 * 60);
const LOGIN_SCREEN_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// The login screen draws its first frame a moment after the on-screen keyboard starts.
const LOGIN_SCREEN_SETTLE: Duration = Duration::from_secs(15);
const SESSION_TIMEOUT: Duration = Duration::from_secs(2 * 60);
const DESKTOP_TIMEOUT: Duration = Duration::from_secs(3 * 60);
const POLL: Duration = Duration::from_secs(5);
/// How often the password is typed at the login screen when no session starts. The first
/// keys can arrive before the password field has the focus.
const LOGIN_ATTEMPTS: u32 = 2;

/// A scenario of the InayOS installer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Name {
    /// Wipes the blank disk with the default layout and checks the finished desktop.
    BlankDisk,
    /// Installs on the blank disk, writes a file in the home folder, reinstalls keeping home,
    /// and checks that the file survived.
    ReinstallKeepHome,
    /// Builds a disk like the laptop's, shrinks its ext4 partition and keeps it as home, and
    /// checks that the home files survived.
    ShrinkExt4,
    /// Installs on the blank disk through the installer's screens, driven by key presses, and
    /// checks the finished desktop.
    GuiInstall,
    /// Installs on the blank disk with Secure Boot on, from firmware in Setup Mode, and checks
    /// the signatures, the guard and the finished desktop.
    SecureBoot,
    /// Starts from the installed disk of the last passed blank-disk run, breaks the boot files
    /// in a pacman transaction, and checks that the guard makes the pre-update snapshot start
    /// next and that the machine boots it.
    BrokenKernel,
    /// Like broken-kernel, with a system that the guard passes and that does not start: its
    /// failed starts alone must bring the pre-update snapshot back.
    BrokenStart,
    /// Like `broken-start`, from the installed disk of the last passed secure-boot run, whose
    /// kernel is the signed one.
    BrokenStartGaming,
    /// Installs on the blank disk with Secure Boot and encryption on, from firmware in Setup
    /// Mode with a TPM, checks that the TPM unlocks both volumes with no prompt and that the
    /// first boot binds them to PCR 7, and keeps the disk with its TPM state and recovery key.
    Encrypted,
    /// Starts from the kept encrypted disk with an empty TPM, and checks that the recovery key
    /// typed at bootvine's prompt unlocks both volumes.
    TpmWiped,
    /// Starts from the installed disk of the last passed blank-disk run, hibernates, and checks
    /// that the next start resumes.
    Hibernate,
    /// Starts from the kept encrypted disk, hibernates, and checks that the next start unlocks
    /// with the TPM and resumes.
    HibernateEncrypted,
    /// Starts from the installed disk of the last passed blank-disk run, hibernates, boots the
    /// USB stick, and checks that the installer refuses the disk without writing to it and that
    /// the system still resumes.
    HibernatedDisk,
    /// Starts from the kept encrypted disk, prepares the volumes with the guard, changes the
    /// Secure Boot database, and checks that the next boots unlock with no prompt while the
    /// guard binds the volumes to the new PCR 7.
    FirmwareDbUpdate,
    /// Starts from the Windows image, installs beside Windows, checks the finished desktop,
    /// and starts Windows once from its firmware entry.
    BesideWindows,
    /// Starts from the Windows image, turns BitLocker on in Windows, and checks that the
    /// installer refuses to install beside it without changing the disk.
    BitlockerOn,
    /// Starts from the Windows image, turns Fast Startup on in Windows and hibernates it, and
    /// checks that the installer refuses to install beside it without changing the disk.
    FastStartupOn,
    /// Starts from the installed disk of the last passed blank-disk run, updates InayOS with
    /// `pacman -Syu` from a signed test repository built from the working tree, and checks the
    /// new package, the guard's hook and the next boot.
    PacmanUpdate,
    /// Starts from the installed disk of the last passed blank-disk run, serves a news feed
    /// with an unread manual-step item, and checks that a pacman upgrade shows it until
    /// `inayos-news` marks it read.
    ArchNews,
    /// Starts from the installed disk of the last passed blank-disk run, runs more pacman
    /// transactions than snapper keeps, and checks that the number cleanup keeps its limits.
    SnapshotCleanup,
    /// Starts from the installed disk of the last passed blank-disk run, changes the system
    /// after a snapshot, rolls back to it from the USB stick, and checks that the system is
    /// back while home kept its files.
    Rollback,
    /// Like rollback, from the kept encrypted disk.
    RollbackEncrypted,
    /// Serves a WPA2 network from a simulated radio, installs on the blank disk with the
    /// answers joining it from the other radio, and checks that the installed system joins it
    /// again by itself.
    Wifi,
    /// Starts from the installed disk of the last passed blank-disk run with two display
    /// outputs, plugs the second display in, unplugs it and plugs it in again, and checks
    /// that each display gets its top bar and dock and that Plasma and KWin keep running.
    Displays,
    /// Starts from the installed disk of the last passed blank-disk run, logs in, suspends
    /// on a machine that offers only s2idle, as the laptop does, wakes the guest with a key
    /// press, and checks that the session and the user services kept running.
    Suspend,
    /// Like suspend, from the kept encrypted disk.
    SuspendEncrypted,
    /// Like suspend, on a machine that offers the deep mode, ACPI S3.
    SuspendDeep,
    /// Like suspend-deep, from the kept encrypted disk.
    SuspendDeepEncrypted,
    /// Starts from the installed disk of the last passed blank-disk run, wakes from a hybrid
    /// sleep with a key press, then cuts the power during a second one, and checks that the
    /// next start resumes.
    HybridSleep,
    /// Like hybrid-sleep, from the kept encrypted disk.
    HybridSleepEncrypted,
    /// Starts from the installed disk of the last passed blank-disk run, runs
    /// suspend-then-hibernate, and checks that the clock alarm wakes the guest after the
    /// delay, that it hibernates and that the next start resumes.
    SuspendThenHibernate,
    /// Like suspend-then-hibernate, from the kept encrypted disk.
    SuspendThenHibernateEncrypted,
}

impl Name {
    pub fn name(self) -> &'static str {
        match self {
            Name::BlankDisk => "blank-disk",
            Name::ReinstallKeepHome => "reinstall-keep-home",
            Name::ShrinkExt4 => "shrink-ext4",
            Name::GuiInstall => "gui-install",
            Name::Wifi => "wifi",
            Name::Displays => "displays",
            Name::Suspend => "suspend",
            Name::SuspendEncrypted => "suspend-encrypted",
            Name::SuspendDeep => "suspend-deep",
            Name::SuspendDeepEncrypted => "suspend-deep-encrypted",
            Name::HybridSleep => "hybrid-sleep",
            Name::HybridSleepEncrypted => "hybrid-sleep-encrypted",
            Name::SuspendThenHibernate => "suspend-then-hibernate",
            Name::SuspendThenHibernateEncrypted => "suspend-then-hibernate-encrypted",
            Name::SecureBoot => "secure-boot",
            Name::BrokenKernel => "broken-kernel",
            Name::BrokenStart => "broken-start",
            Name::BrokenStartGaming => "broken-start-gaming",
            Name::Encrypted => "encrypted",
            Name::TpmWiped => "tpm-wiped",
            Name::Hibernate => "hibernate",
            Name::HibernateEncrypted => "hibernate-encrypted",
            Name::HibernatedDisk => "hibernated-disk",
            Name::FirmwareDbUpdate => "firmware-db-update",
            Name::BesideWindows => "beside-windows",
            Name::BitlockerOn => "bitlocker-on",
            Name::FastStartupOn => "fast-startup-on",
            Name::PacmanUpdate => "pacman-update",
            Name::ArchNews => "arch-news",
            Name::SnapshotCleanup => "snapshot-cleanup",
            Name::Rollback => "rollback",
            Name::RollbackEncrypted => "rollback-encrypted",
        }
    }

    /// The firmware of the scenario's guest. Secure Boot needs the Secure Boot firmware build,
    /// and encryption a TPM. A scenario that starts from a kept disk boots the firmware it was
    /// installed with. The plain hibernation scenarios have no TPM: with one, OVMF moves an
    /// ACPI table between boots now and then, and the kernel refuses to resume into a
    /// different memory map. The Windows scenarios boot the firmware of the Windows image.
    fn boot(self) -> Boot {
        match self {
            Name::SecureBoot | Name::Encrypted => Boot::SecureUefiWithTpm,
            Name::BesideWindows | Name::BitlockerOn | Name::FastStartupOn => Os::Windows.boot(),
            Name::BrokenKernel
            | Name::BrokenStart
            | Name::BrokenStartGaming
            | Name::Hibernate
            | Name::HibernatedDisk
            | Name::TpmWiped
            | Name::HibernateEncrypted
            | Name::FirmwareDbUpdate
            | Name::PacmanUpdate
            | Name::ArchNews
            | Name::SnapshotCleanup
            | Name::Rollback
            | Name::RollbackEncrypted
            | Name::Displays
            | Name::Suspend
            | Name::SuspendEncrypted
            | Name::SuspendDeep
            | Name::SuspendDeepEncrypted
            | Name::HybridSleep
            | Name::HybridSleepEncrypted
            | Name::SuspendThenHibernate
            | Name::SuspendThenHibernateEncrypted => self
                .starts_from()
                .expect("these scenarios start from a kept disk")
                .boot(),
            Name::BlankDisk
            | Name::ReinstallKeepHome
            | Name::ShrinkExt4
            | Name::GuiInstall
            | Name::Wifi => Boot::Uefi,
        }
    }

    /// The kept installed disk the scenario starts from instead of a blank one.
    fn starts_from(self) -> Option<Kept> {
        match self {
            Name::BrokenKernel
            | Name::BrokenStart
            | Name::Hibernate
            | Name::HibernatedDisk
            | Name::PacmanUpdate
            | Name::ArchNews
            | Name::SnapshotCleanup
            | Name::Rollback
            | Name::Displays
            | Name::Suspend
            | Name::SuspendDeep
            | Name::HybridSleep
            | Name::SuspendThenHibernate => Some(Kept::Plain),
            Name::BrokenStartGaming => Some(Kept::Gaming),
            Name::TpmWiped
            | Name::HibernateEncrypted
            | Name::FirmwareDbUpdate
            | Name::RollbackEncrypted
            | Name::SuspendEncrypted
            | Name::SuspendDeepEncrypted
            | Name::HybridSleepEncrypted
            | Name::SuspendThenHibernateEncrypted => Some(Kept::Encrypted),
            Name::BlankDisk
            | Name::ReinstallKeepHome
            | Name::ShrinkExt4
            | Name::GuiInstall
            | Name::Wifi
            | Name::SecureBoot
            | Name::Encrypted
            | Name::BesideWindows
            | Name::BitlockerOn
            | Name::FastStartupOn => None,
        }
    }

    /// Whether the scenario starts from the clean Windows image instead of a blank disk.
    fn starts_from_windows(self) -> bool {
        matches!(
            self,
            Name::BesideWindows | Name::BitlockerOn | Name::FastStartupOn
        )
    }

    /// The guest whose virtual hardware the scenario boots. A disk that holds Windows keeps
    /// the Windows guest's SATA disk, network card and display, which Windows drives without
    /// extra drivers. The USB stick and InayOS drive them too.
    fn guest(self) -> Os {
        if self.starts_from_windows() {
            Os::Windows
        } else {
            OS
        }
    }

    /// The Secure Boot answer of the scenario's installs. The firmware of the Windows image has
    /// no Secure Boot keys, so the Windows scenarios install with Secure Boot off.
    fn secure_boot(self) -> bool {
        matches!(self, Name::SecureBoot | Name::Encrypted)
    }

    /// The kept installed disk that a passed run of the scenario replaces.
    fn keeps(self) -> Option<Kept> {
        match self {
            Name::BlankDisk => Some(Kept::Plain),
            Name::SecureBoot => Some(Kept::Gaming),
            Name::Encrypted => Some(Kept::Encrypted),
            _ => None,
        }
    }

    /// Whether the scenario boots the USB stick image.
    fn needs_iso(self) -> bool {
        self.starts_from().is_none()
            || matches!(
                self,
                Name::HibernatedDisk | Name::Rollback | Name::RollbackEncrypted
            )
    }

    /// The host programs that the scenario's packages need: makepkg for every package, and
    /// repo-add and gpg for the signed test repository.
    fn package_tools(self) -> &'static [(&'static str, host::Fix)] {
        const PACKAGES: &[(&str, host::Fix)] = &[("makepkg", host::Fix::Pacman("pacman"))];
        const REPOSITORY: &[(&str, host::Fix)] = &[
            ("makepkg", host::Fix::Pacman("pacman")),
            ("repo-add", host::Fix::Pacman("pacman")),
            ("gpg", host::Fix::Pacman("gnupg")),
            ("gpgconf", host::Fix::Pacman("gnupg")),
        ];
        match self {
            Name::PacmanUpdate | Name::ArchNews => REPOSITORY,
            Name::SnapshotCleanup | Name::Rollback | Name::RollbackEncrypted => PACKAGES,
            _ => &[],
        }
    }

    /// The boot choice of the scenario's install.
    fn boot_choice(self) -> BootChoice {
        match self {
            Name::Encrypted => BootChoice::Encrypted,
            // Beside Windows, the firmware is not in Setup Mode: the gaming choice installs anyway.
            // The reinstall takes the classic choice after it.
            Name::SecureBoot | Name::BesideWindows | Name::ReinstallKeepHome => BootChoice::Gaming,
            _ => BootChoice::Classic,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ScenarioError {
    #[error(transparent)]
    Paths(#[from] PathsError),
    #[error(transparent)]
    Host(#[from] HostError),
    #[error(transparent)]
    Lock(#[from] LockError),
    #[error(transparent)]
    Ssh(#[from] SshError),
    #[error(transparent)]
    Disk(#[from] DiskError),
    #[error("no USB stick image in {0}; build it with: cargo xtask vm usb build")]
    NoIso(PathBuf),
    #[error(transparent)]
    NoInstalledDisk(#[from] installed::NoInstalledDisk),
    #[error(transparent)]
    Binary(#[from] BinaryError),
    #[error(
        "the {name} scenario failed: {error}\nthe disk, logs, screenshots and answers files are kept in {kept}"
    )]
    Failed {
        name: &'static str,
        error: Box<StepError>,
        kept: PathBuf,
    },
    #[error(
        "the {name} scenario failed: {error}\nkeeping the failed disk failed too, so it is still in {work}: {keep}"
    )]
    NotKept {
        name: &'static str,
        error: Box<StepError>,
        work: PathBuf,
        keep: io::Error,
    },
    #[error(
        "the {name} scenario passed, but its screenshots could not be copied to {last_pass}: {error}\nthe layer is still in {work}"
    )]
    PassNotKept {
        name: &'static str,
        last_pass: PathBuf,
        work: PathBuf,
        error: io::Error,
    },
    #[error(
        "the {name} scenario passed, but its installed disk could not be kept in {installed}: {error}"
    )]
    InstalledNotKept {
        name: &'static str,
        installed: PathBuf,
        error: io::Error,
    },
}

/// A failure of one step of a running scenario.
#[derive(Debug, thiserror::Error)]
pub enum StepError {
    #[error(transparent)]
    Vm(#[from] VmError),
    #[error(transparent)]
    Ssh(#[from] SshError),
    #[error(transparent)]
    Qmp(#[from] QmpError),
    #[error(transparent)]
    Seed(#[from] SeedError),
    #[error("could not write {0}: {1}")]
    Io(PathBuf, io::Error),
    #[error("the guest did not power off within {0:?}")]
    NoPowerOff(Duration),
    #[error("{what} within {timeout:?}{}", last.as_ref().map(|last| format!("; last: {last}")).unwrap_or_default())]
    NotReached {
        what: String,
        timeout: Duration,
        last: Option<String>,
    },
    #[error("{0}")]
    Check(String),
    #[error("could not copy {package} into the live system: {error}")]
    Copy {
        package: &'static str,
        error: SshError,
    },
    #[error(transparent)]
    Binary(#[from] BinaryError),
    #[error(transparent)]
    Repository(#[from] test_repository::RepositoryError),
    #[error("could not build the InayOS packages: {0}")]
    Packages(#[from] crate::packages::PackageError),
}

/// Runs the scenario `name` on a new layer. With `watch`, a viewer window shows the guest
/// display.
pub fn run(name: Name, watch: bool, repository: &Path) -> Result<(), ScenarioError> {
    let paths = Paths::from_env()?;
    host::check_boot(OS, name.boot())?;
    host::check_commands(name.package_tools())?;
    let _lock = VmLock::acquire(&paths.lock())?;
    let iso = paths.usb_iso();
    if name.needs_iso() && !iso.is_file() {
        return Err(ScenarioError::NoIso(iso));
    }
    let windows_image = paths.image(Os::Windows);
    let installed = match name.starts_from() {
        Some(kept) => Some(installed::find(
            kept,
            &paths.scenario_installed(kept.folder()),
        )?),
        None => None,
    };
    let key = SshKey::ensure(&paths.ssh_key())?;
    let binaries = binary::build(OS, repository)?;
    let work = paths.scenario_work(name.name());
    let failed = paths.scenario_failed(name.name());
    disk::discard(&failed)?;
    match &installed {
        None if name.starts_from_windows() => {
            println!(
                "vm: creating a throwaway layer over the Windows image in {}",
                windows_image.dir().display()
            );
            disk::layer_over(&windows_image, &work, name.boot())?;
        }
        Some(installed) => {
            println!(
                "vm: creating a throwaway layer over the installed disk in {}, {}",
                installed.dir().display(),
                installed::describe(installed)
            );
            disk::layer_over(installed, &work, name.boot())?;
        }
        None => {
            println!("vm: creating a blank {TARGET_DISK_SIZE} target disk");
            disk::blank(&work, TARGET_DISK_SIZE, name.boot())?;
        }
    }
    let installed_copy = name
        .keeps()
        .map(|kept| paths.scenario_installed_copy(kept.folder()));

    let mut scenario = Scenario {
        watch,
        public_key: key.public()?,
        key,
        iso,
        layer: work.clone(),
        runtime: paths.runtime(),
        binaries,
        vm: None,
        boots: 0,
        boot: name.boot(),
        guest: name.guest(),
        secure_boot: name.secure_boot(),
        boot_choice: name.boot_choice(),
        wifi: name == Name::Wifi,
        displays: if name == Name::Displays { 2 } else { 1 },
        deep_sleep: !matches!(name, Name::Suspend | Name::SuspendEncrypted),
        installed: installed.clone(),
        installed_copy: installed_copy.clone(),
        repository: repository.to_owned(),
    };
    let result = scenario.steps(name);
    let vm = scenario.vm.take();
    match result {
        Ok(()) => {
            if let Some(vm) = vm {
                vm.shut_down(POWER_OFF_TIMEOUT);
            }
            let last_pass = paths.scenario_last_pass(name.name());
            let kept = keep_screenshots(work.dir(), &last_pass).map_err(|error| {
                ScenarioError::PassNotKept {
                    name: name.name(),
                    last_pass: last_pass.clone(),
                    work: work.dir().to_owned(),
                    error,
                }
            });
            if kept.is_ok() {
                disk::discard(&work)?;
                println!(
                    "vm: the {} scenario passed; its screenshots are in {}",
                    name.name(),
                    last_pass.display()
                );
            }
            if let (Some(copy), Some(kept)) = (&installed_copy, name.keeps()) {
                let installed = paths.scenario_installed(kept.folder());
                if let Err(error) = installed::promote(copy, &installed, name.name()) {
                    if let Err(remove_error) = installed::remove(copy) {
                        eprintln!(
                            "vm: could not remove the installed disk copy {}: {remove_error}",
                            copy.dir().display()
                        );
                    }
                    return Err(ScenarioError::InstalledNotKept {
                        name: name.name(),
                        installed: installed.dir().to_owned(),
                        error,
                    });
                }
                println!(
                    "vm: the installed disk is kept in {} for the scenarios that start from it",
                    installed.dir().display()
                );
            }
            kept
        }
        Err(error) => {
            if let Some(copy) = &installed_copy
                && let Err(remove_error) = installed::remove(copy)
            {
                eprintln!(
                    "vm: could not remove the installed disk copy {}: {remove_error}",
                    copy.dir().display()
                );
            }
            if let Some(vm) = vm {
                let screen = work.dir().join("screen.png");
                if let Err(screen_error) = vm.qmp().and_then(|mut qmp| qmp.screendump(&screen)) {
                    eprintln!("vm: could not save the last screen: {screen_error}");
                }
                vm.shut_down(POWER_OFF_TIMEOUT);
            }
            match fs::rename(work.dir(), failed.dir()) {
                Ok(()) => Err(ScenarioError::Failed {
                    name: name.name(),
                    error: Box::new(error),
                    kept: failed.dir().to_owned(),
                }),
                Err(keep) => Err(ScenarioError::NotKept {
                    name: name.name(),
                    error: Box::new(error),
                    work: work.dir().to_owned(),
                    keep,
                }),
            }
        }
    }
}

/// One scenario in progress, with the guest that runs now.
struct Scenario {
    watch: bool,
    key: SshKey,
    public_key: String,
    iso: PathBuf,
    layer: Layer,
    runtime: PathBuf,
    /// The installers built from the working tree, which replace the copies on the USB stick
    /// image, so a scenario tests the working tree without a new image.
    binaries: Vec<Binary>,
    vm: Option<Vm>,
    /// The number of boots so far, which names the serial log of each boot.
    boots: u32,
    /// The firmware of the guest.
    boot: Boot,
    /// The guest whose virtual hardware each boot has.
    guest: Os,
    /// The Secure Boot answer of the installs.
    secure_boot: bool,
    /// The boot choice of the installs.
    boot_choice: BootChoice,
    /// Whether the answers join the test Wi-Fi network.
    wifi: bool,
    /// The display outputs of the guest.
    displays: u8,
    deep_sleep: bool,
    /// The kept installed disk the scenario started from.
    installed: Option<Layer>,
    /// Where a scenario that keeps its installed disk copies it before its first boot.
    installed_copy: Option<Layer>,
    /// The working tree, whose packaging folder the scenarios build packages from.
    repository: PathBuf,
}

impl Scenario {
    fn steps(&mut self, name: Name) -> Result<(), StepError> {
        match name {
            Name::BlankDisk => {
                let live = self.boot_live()?;
                self.check_live_agents(&live)?;
                self.check_live_firmware_log(&live)?;
                self.install(
                    &live,
                    &DiskChoice::WipeDisk {
                        device: DEVICE,
                        system_size_gib: SYSTEM_SIZE_GIB,
                    },
                    "wipe-disk",
                )?;
                self.power_off(&live, "systemctl poweroff")?;
                self.copy_installed_disk()?;
                let user = self.boot_installed()?;
                self.check_drivers(&user)?;
                self.check_desktop(&user)
            }
            Name::SecureBoot => {
                self.install_on_blank_disk()?;
                self.copy_installed_disk()?;
                let user = self.boot_installed()?;
                self.check_secure_boot(&user)?;
                self.check_anti_cheat(&user)?;
                self.check_guard_after_install(&user)?;
                self.check_desktop(&user)
            }
            Name::BrokenKernel => {
                let user = self.boot_installed()?;
                self.put_fresh_guard(&user)?;
                let snapshot = self.break_boot_files(&user)?;
                self.check_guard_caught(&user, snapshot)?;
                self.power_off(&user, &user_power_off())?;
                let user = self.boot_installed()?;
                self.check_booted_snapshot(&user, snapshot)
            }
            Name::BrokenStart | Name::BrokenStartGaming => {
                let user = self.boot_installed()?;
                self.put_fresh_guard(&user)?;
                let snapshot = self.break_start(&user)?;
                self.check_guard_passed(&user, snapshot)?;
                self.power_off(&user, &user_power_off())?;
                let user = self.boot_installed()?;
                self.check_booted_snapshot(&user, snapshot)
            }
            Name::ReinstallKeepHome => {
                self.install_on_blank_disk()?;
                let user = self.boot_installed()?;
                self.check_start(&user, "cachyos-eac", "\\EFI\\cachyos-eac\\")?;
                println!("vm: writing ~/{MARKER} in the installed system");
                user.run(&format!("printf '%s\\n' '{MARKER_TEXT}' > ~/{MARKER}"))?;
                let owner_before = user.run("stat -c '%u %g' ~")?;
                self.power_off(&user, &user_power_off())?;

                self.boot_choice = BootChoice::Classic;
                let live = self.boot_live()?;
                self.install(
                    &live,
                    &DiskChoice::ReinstallKeepHome {
                        device: DEVICE,
                        efi_partition: "/dev/vda1",
                        system_partition: "/dev/vda2",
                        home_partition: "/dev/vda3",
                    },
                    "reinstall",
                )?;
                self.power_off(&live, "systemctl poweroff")?;
                let user = self.boot_installed()?;
                self.check_start(&user, "arch", "\\EFI\\systemd\\")?;
                let kept = user.run(&format!("cat ~/{MARKER} && stat -c %U ~/{MARKER}"))?;
                if kept != format!("{MARKER_TEXT}\n{GUEST_USER}\n") {
                    return Err(StepError::Check(format!(
                        "~/{MARKER} after the reinstall is not the file written before it, owned by {GUEST_USER}: {kept:?}"
                    )));
                }
                let owner_after = user.run("stat -c '%u %g' ~ && id -u && id -g")?;
                let ids = owner_before.trim().replace(' ', "\n");
                if owner_after != format!("{}\n{ids}\n", owner_before.trim()) {
                    return Err(StepError::Check(format!(
                        "the home folder was owned by uid and gid {}, but after the reinstall the home owner, uid and gid are {owner_after:?}",
                        owner_before.trim()
                    )));
                }
                println!(
                    "vm: ~/{MARKER} survived the reinstall, and the user kept its uid and gid"
                );
                self.check_desktop(&user)
            }
            Name::Displays => {
                let user = self.boot_installed()?;
                self.check_desktop(&user)?;
                self.check_displays(&user)
            }
            Name::Suspend
            | Name::SuspendEncrypted
            | Name::SuspendDeep
            | Name::SuspendDeepEncrypted
            | Name::HybridSleep
            | Name::HybridSleepEncrypted
            | Name::SuspendThenHibernate
            | Name::SuspendThenHibernateEncrypted => {
                let (kind, encrypted) =
                    suspend::sleep_of(name).expect("every sleep scenario has its sleep");
                self.sleep_scenario(kind, encrypted)
            }
            Name::Wifi => {
                let live = self.boot_live()?;
                self.serve_wifi(&live, "live", "")?;
                self.install(
                    &live,
                    &DiskChoice::WipeDisk {
                        device: DEVICE,
                        system_size_gib: SYSTEM_SIZE_GIB,
                    },
                    "wipe-disk",
                )?;
                self.check_wifi_joined(&live, "the live system")?;
                self.power_off(&live, "systemctl poweroff")?;
                let user = self.boot_installed()?;
                self.serve_wifi(&user, "installed", &sudo(""))?;
                self.check_wifi_joined(&user, "the installed system")?;
                // Joining loaded the Wi-Fi regulatory database, a firmware file of the stick.
                user.run("pacman -Q wireless-regdb").map_err(|error| {
                    StepError::Check(format!(
                        "the live system loaded regulatory.db, and the install lacks wireless-regdb: {error}"
                    ))
                })?;
                Ok(())
            }
            Name::GuiInstall => {
                self.install_through_gui()?;
                let user = self.boot_installed()?;
                self.check_desktop(&user)
            }
            Name::Encrypted => {
                self.install_on_blank_disk()?;
                self.copy_installed_disk()?;
                let user = self.boot_installed()?;
                self.check_unlocked_without_prompt("first-boot")?;
                self.save_recovery_key(&user)?;
                self.check_secure_boot(&user)?;
                self.check_guard_boot_ran(&user)?;
                self.check_tpm_enrolled(&user, "first-boot")?;
                self.check_guard_reports_pcr7(&user)?;
                self.power_off(&user, &user_power_off())?;
                let user = self.boot_installed()?;
                self.check_unlocked_without_prompt("second-boot")?;
                self.check_tpm_enrolled(&user, "second-boot")?;
                self.check_desktop(&user)
            }
            Name::TpmWiped => {
                let key = self.kept_recovery_key()?;
                self.replace_tpm_state()?;
                let user = self.boot_with_recovery_key(&key)?;
                self.check_volumes_open(&user)
            }
            Name::Hibernate | Name::HibernateEncrypted => {
                let user = self.boot_installed()?;
                let user = if name == Name::HibernateEncrypted {
                    self.check_unlocked_without_prompt("first-boot")?;
                    // The guard's first boot binds the volumes to PCR 7 before the machine sleeps.
                    self.check_guard_boot_ran(&user)?;
                    // With the TPM, the firmware gave the first boot after the install another
                    // memory map than later boots, and a resume refuses an image made under
                    // another memory map, so the machine hibernates from its second boot.
                    self.save_memory_map(&user, "first-boot")?;
                    self.power_off(&user, &sudo("systemctl poweroff"))?;
                    self.boot_installed()?
                } else {
                    user
                };
                self.wait_for_swap_file(&user)?;
                let marker = self.start_marker(&user)?;
                self.hibernate(&user)?;
                let user = self.boot_installed()?;
                self.check_resumed(&user, &marker)
            }
            Name::HibernatedDisk => {
                let user = self.boot_installed()?;
                self.wait_for_swap_file(&user)?;
                let marker = self.start_marker(&user)?;
                self.hibernate(&user)?;
                let live = self.boot_live()?;
                self.check_hibernated_disk_refused(&live)?;
                self.power_off(&live, "systemctl poweroff")?;
                let user = self.boot_installed()?;
                self.check_resumed(&user, &marker)
            }
            Name::FirmwareDbUpdate => {
                let user = self.boot_installed()?;
                self.check_unlocked_without_prompt("first-boot")?;
                self.check_guard_boot_ran(&user)?;
                self.put_fresh_guard(&user)?;
                let before = self.check_tpm_enrolled(&user, "before")?;
                self.prepare_firmware_update(&user)?;
                self.update_secure_boot_db(&user)?;
                self.power_off(&user, &user_power_off())?;
                let user = self.boot_installed()?;
                self.check_unlocked_without_prompt("after-db-update")?;
                self.check_guard_boot_ran(&user)?;
                let after = self.check_tpm_enrolled(&user, "after-db-update")?;
                let missing = encryption::missing_reenrollment(&before, &after);
                if !missing.is_empty() {
                    return Err(StepError::Check(format!(
                        "check-boot did not bind {} to the new PCR 7: no new PCR 7 keyslot",
                        missing.join(" and ")
                    )));
                }
                self.power_off(&user, &user_power_off())?;
                let user = self.boot_installed()?;
                self.check_unlocked_without_prompt("third-boot")?;
                self.check_tpm_enrolled(&user, "third-boot")?;
                Ok(())
            }
            Name::BesideWindows => {
                let efi_uuid = self.install_beside_windows()?;
                let user = self.boot_inayos_by_default("after-install")?;
                self.check_own_efi(&user, &efi_uuid)?;
                self.check_desktop(&user)?;
                self.start_windows_once(user)?;
                let user = self.boot_inayos_by_default("after-windows")?;
                self.power_off(&user, &user_power_off())
            }
            Name::BitlockerOn => {
                let windows = self.boot_windows()?;
                self.run_windows_script(&windows, "bitlocker-on", windows::BITLOCKER_SCRIPT)?;
                self.shut_down_windows(&windows, "shutdown /s /t 0")?;
                self.check_beside_windows_refused(windows_checks::BITLOCKER_MESSAGE, "bitlocker")
            }
            Name::FastStartupOn => {
                let windows = self.boot_windows()?;
                self.run_windows_script(&windows, "fast-startup-on", windows::FAST_STARTUP_SCRIPT)?;
                // In this guest a hybrid shutdown is a full one, so Windows hibernates.
                self.shut_down_windows(&windows, "shutdown /h")?;
                self.check_beside_windows_refused(
                    windows_checks::FAST_STARTUP_MESSAGE,
                    "fast-startup",
                )
            }
            Name::PacmanUpdate => self.check_pacman_update(),
            Name::ArchNews => self.check_arch_news(),
            Name::SnapshotCleanup => self.check_snapshot_cleanup(),
            Name::Rollback | Name::RollbackEncrypted => self.check_rollback(),
            Name::ShrinkExt4 => {
                let live = self.boot_live()?;
                println!("vm: building a disk like the laptop's");
                let script = self.write("laptop-disk.sh", LAPTOP_DISK_SCRIPT)?;
                live.copy_to(&script, "/root/laptop-disk.sh")?;
                live.run_logged(
                    &format!(
                        "bash /root/laptop-disk.sh {DEVICE} {GUEST_USER} {OLD_USER_ID} {LIVE_CHECKSUMS} {LIVE_EFI_UUID} {LIVE_EFI_CHECKSUMS}"
                    ),
                    &self.log("laptop-disk"),
                )?;
                let checksums = self.layer.dir().join("home-checksums.txt");
                live.copy_from(LIVE_CHECKSUMS, &checksums)?;
                let efi_checksums = self.layer.dir().join("efi-checksums.txt");
                live.copy_from(LIVE_EFI_CHECKSUMS, &efi_checksums)?;
                let efi_uuid = live.run(&format!("cat {LIVE_EFI_UUID}"))?.trim().to_owned();
                self.install(
                    &live,
                    &DiskChoice::ShrinkExt4KeepHome {
                        device: DEVICE,
                        system_size_gib: SHRINK_SIZE_GIB,
                        efi_partition: "/dev/vda1",
                        home_partition: "/dev/vda2",
                    },
                    "shrink",
                )?;
                self.power_off(&live, "systemctl poweroff")?;
                let user = self.boot_installed()?;
                self.check_shrunk_disk(&user, &checksums, &efi_checksums, &efi_uuid)?;
                self.check_desktop(&user)
            }
        }
    }

    /// Checks that the live user can start Claude Code and pi with the `ai` configuration: the
    /// instructions, the skills Claude Code reads through its links, the settings and the
    /// tools the agents call. Logging in needs an account, so the check stops before it.
    /// Checks that the stick's kernel logs each firmware file it loads, which the drivers
    /// module of the install reads.
    fn check_live_firmware_log(&mut self, live: &Guest) -> Result<(), StepError> {
        println!("vm: checking that the live kernel logs the firmware files it loads");
        live.run(
            "grep -qw 'firmware_class.dyndbg=+p' /proc/cmdline \
             && grep 'drivers/base/firmware_loader/main.c' /proc/dynamic_debug/control | grep -q ' =p '",
        )
        .map_err(|error| {
            StepError::Check(format!(
                "the live kernel does not log the firmware files it loads: {error}"
            ))
        })?;
        Ok(())
    }

    /// Checks that the install kept no firmware package that this machine does not load, and
    /// that `inayos-setup verify drivers` finds everything the hardware needs. The virtual hardware
    /// loads no firmware. `script` gives sudo the terminal it asks the password on. The
    /// password comes a few seconds later, because sudo discards what the terminal holds
    /// when it turns echo off.
    fn check_drivers(&mut self, user: &Guest) -> Result<(), StepError> {
        println!("vm: checking the drivers of the installed system");
        let firmware = user.run("pacman -Qq | grep '^linux-firmware' || true")?;
        if !firmware.trim().is_empty() {
            return Err(StepError::Check(format!(
                "the virtual machine loads no firmware, but the install kept {}",
                firmware.split_whitespace().collect::<Vec<_>>().join(", ")
            )));
        }
        user.run_logged(
            &format!(
                "(sleep 5; printf '%s\n' '{GUEST_PASSWORD}') | script --quiet --return --command 'inayos-setup verify drivers' /dev/null"
            ),
            &self.log("drivers-check"),
        )
        .map_err(|error| StepError::Check(format!("inayos-setup verify drivers failed: {error}")))?;
        Ok(())
    }

    fn check_live_agents(&mut self, live: &Guest) -> Result<(), StepError> {
        println!("vm: checking the agents of the live user");
        let script = "set -e\n\
            as_live() { runuser -u live -- env HOME=/home/live PATH=/home/live/.local/bin:/usr/local/bin:/usr/bin \"$@\"; }\n\
            as_live claude --version\n\
            as_live pi --version\n\
            as_live git --version\n\
            as_live rg --version | head -n 1\n\
            for skill in /home/live/.claude/skills/*; do\n\
            test -f \"$skill/SKILL.md\" || { echo \"no SKILL.md in $skill\" >&2; exit 1; }\n\
            done\n\
            test -f /home/live/.pi/agent/AGENTS.md\n\
            test -f /home/live/.claude/CLAUDE.md\n\
            jq -e .hooks /home/live/.claude/settings.json >/dev/null\n\
            foreign=$(find /home/live ! -user live)\n\
            test -z \"$foreign\" || { echo \"not owned by live: $foreign\"; exit 1; }\n";
        let output = live
            .run(&format!("bash -c '{}'", script.replace('\'', "'\\''")))
            .map_err(|error| StepError::Check(format!("the live agents do not start: {error}")))?;
        println!("vm: the live agents start:\n{}", output.trim_end());
        Ok(())
    }

    /// Plugs the second display in, unplugs it and plugs it in again through the connector's
    /// sysfs status, which sends the same hotplug event as a cable. Checks after each change
    /// that every connected display has one top bar and one dock and that the Plasma shell and
    /// KWin kept their processes.
    fn check_displays(&mut self, user: &Guest) -> Result<(), StepError> {
        let probe = self.write("panels.js", PANELS_SCRIPT)?;
        user.copy_to(&probe, "/tmp/inayos-panels.js")?;
        let pids = |user: &Guest| -> Result<String, StepError> {
            Ok(user.run(&format!(
                "pgrep -u {GUEST_USER} -x plasmashell && pgrep -u {GUEST_USER} -x kwin_wayland"
            ))?)
        };
        let before = pids(user)?;
        // Plasma keeps the panels of an unplugged display for when it comes back, and the
        // layout scripts leave them alone, so the unplugged step still sees two screens' panels.
        let steps = [
            ("on", 2, 2, "plugged-in"),
            ("off", 1, 2, "unplugged"),
            ("on", 2, 2, "plugged-in-again"),
        ];
        for (status, screens, panel_screens, label) in steps {
            println!("vm: setting the second display {status}");
            user.run(&sudo(&format!(
                "sh -c 'for connector in /sys/class/drm/card*-Virtual-2; do echo {status} > \"$connector/status\"; done'"
            )))?;
            let expected = expected_panels(screens, panel_screens);
            let mut seen = String::new();
            self.wait_until(
                &format!("Plasma reports {expected:?}"),
                DISPLAY_TIMEOUT,
                || {
                    let output = user.run(
                        "DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus \
                         qdbus6 org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript \
                         \"$(cat /tmp/inayos-panels.js)\"",
                    );
                    match output {
                        Ok(text) => {
                            seen = text.trim().to_owned();
                            Ok(if seen == expected {
                                Ok(())
                            } else {
                                Err(format!("Plasma has {seen:?}, not {expected:?}"))
                            })
                        }
                        Err(SshError::Failed { stderr, .. }) => Ok(Err(stderr)),
                        Err(error) => Err(error.into()),
                    }
                },
            )?;
            if status == "off" {
                thread::sleep(UNPLUG_SETTLE);
            }
            let now = pids(user)?;
            if now != before {
                return Err(StepError::Check(format!(
                    "the Plasma shell or KWin restarted after the display was {label}: pids {before:?}, now {now:?}"
                )));
            }
            self.screenshot(&format!("display-{label}.png"))?;
            println!("vm: {seen}, and Plasma and KWin kept running");
        }
        Ok(())
    }

    /// Serves the test Wi-Fi network from a simulated radio of `guest`, running the script with
    /// `prefix`, such as sudo for a user.
    fn serve_wifi(&mut self, guest: &Guest, label: &str, prefix: &str) -> Result<(), StepError> {
        println!("vm: serving the Wi-Fi network {WIFI_SSID} on {label}");
        let script = self.write("wifi-ap.sh", WIFI_ACCESS_POINT_SCRIPT)?;
        guest.copy_to(&script, "/tmp/wifi-ap.sh")?;
        guest.run_logged(
            &format!("{prefix}bash /tmp/wifi-ap.sh {WIFI_SSID} {WIFI_PASSPHRASE}"),
            &self.log(&format!("wifi-ap-{label}")),
        )?;
        Ok(())
    }

    /// Waits until wlan0 of `guest` is connected to the test network with an address from its
    /// DHCP server.
    fn check_wifi_joined(&mut self, guest: &Guest, what: &str) -> Result<(), StepError> {
        println!("vm: waiting until {what} joins {WIFI_SSID}");
        self.wait_until(
            &format!("wlan0 of {what} is connected to {WIFI_SSID} with a 10.42.42 address"),
            WIFI_TIMEOUT,
            || {
                run_succeeds(
                    guest,
                    &format!(
                        "nmcli -g GENERAL.STATE,GENERAL.CONNECTION device show wlan0 | grep -qx '{WIFI_SSID}' \
                         && ip -4 -o address show dev wlan0 | grep -q ' 10\\.42\\.42\\.'"
                    ),
                )
            },
        )?;
        println!("vm: {what} joined {WIFI_SSID}");
        Ok(())
    }

    /// Checks that the system runs the kernel whose version holds `kernel`, and that the
    /// firmware's only InayOS entry starts a loader in the folder `loader`.
    fn check_start(&self, user: &Guest, kernel: &str, loader: &str) -> Result<(), StepError> {
        let version = user.run("uname -r")?;
        let listing = user.run(&sudo("efibootmgr"))?;
        let own: Vec<&str> = listing
            .lines()
            .filter(|line| line.contains(" InayOS\t"))
            .collect();
        if version.contains(kernel) && own.len() == 1 && own[0].contains(loader) {
            println!("vm: {} starts through {loader}", version.trim());
            return Ok(());
        }
        Err(StepError::Check(format!(
            "expected a {kernel} kernel and one InayOS firmware entry in {loader}, found {} and {own:?}",
            version.trim()
        )))
    }

    /// Boots the stick and installs on the blank target disk with the default layout.
    fn install_on_blank_disk(&mut self) -> Result<(), StepError> {
        let live = self.boot_live()?;
        self.install(
            &live,
            &DiskChoice::WipeDisk {
                device: DEVICE,
                system_size_gib: SYSTEM_SIZE_GIB,
            },
            "wipe-disk",
        )?;
        self.power_off(&live, "systemctl poweroff")
    }

    /// Copies the installed disk and its UEFI variables, before the installed system first
    /// boots, to the place that replaces the kept installed disk when the scenario passes.
    fn copy_installed_disk(&mut self) -> Result<(), StepError> {
        let Some(copy) = self.installed_copy.clone() else {
            return Ok(());
        };
        println!("vm: copying the installed disk to {}", copy.dir().display());
        installed::copy(&self.layer, &copy, self.boot)
            .map_err(|error| StepError::Io(copy.disk(), error))
    }

    /// Boots the USB stick image with the seed disc and waits until root accepts SSH.
    fn boot_live(&mut self) -> Result<Guest, StepError> {
        let seed_iso = self.layer.dir().join("seed.iso");
        if !seed_iso.is_file() {
            let key = serde_json::Value::from(self.public_key.as_str()).to_string();
            let files = [
                SeedFile {
                    name: "user-data",
                    content: LIVE_USER_DATA.replace("@KEY@", &key),
                    executable: false,
                },
                SeedFile {
                    name: "meta-data",
                    content: "instance-id: inayos-live\nlocal-hostname: archiso\n".to_owned(),
                    executable: false,
                },
            ];
            seed::build(
                SEED_LABEL,
                &files,
                &self.layer.dir().join("seed"),
                &seed_iso,
            )?;
        }
        println!("vm: booting the USB stick");
        self.start(Media {
            boot: Some(self.iso.clone()),
            attached: vec![seed_iso],
        })?;
        let guest = Guest::new(self.key.clone(), "root", SSH_PORT);
        self.wait_for_ssh(&guest)?;
        Ok(guest)
    }

    /// Boots the target disk without the stick and waits until the new user accepts SSH.
    fn boot_installed(&mut self) -> Result<Guest, StepError> {
        println!("vm: booting the installed system");
        self.start(Media::default())?;
        let guest = Guest::new(self.key.clone(), GUEST_USER, SSH_PORT);
        self.wait_for_ssh(&guest)?;
        Ok(guest)
    }

    fn start(&mut self, media: Media) -> Result<(), StepError> {
        self.boots += 1;
        let machine = Machine {
            os: self.guest,
            boot: self.boot,
            layer: self.layer.clone(),
            sockets: Sockets::in_dir(&self.runtime),
            media,
            displays: self.displays,
            deep_sleep: self.deep_sleep,
            serial: Some(
                self.layer
                    .dir()
                    .join(format!("serial-boot-{}.log", self.boots)),
            ),
        };
        self.vm = Some(Vm::start(&machine, &self.runtime, self.watch)?);
        Ok(())
    }

    /// The boot answers of the install.
    fn boot_answers(&self) -> BootAnswers {
        BootAnswers {
            choice: self.boot_choice,
            secure_boot: self.secure_boot,
        }
    }

    fn vm(&mut self) -> &mut Vm {
        self.vm.as_mut().expect("a guest runs during this step")
    }

    fn wait_for_ssh(&mut self, guest: &Guest) -> Result<(), StepError> {
        println!("vm: waiting for SSH");
        guest
            .wait_until_ready(self.vm(), SSH_TIMEOUT)
            .map_err(StepError::from)
    }

    /// Writes the answers file for `disk` into the layer, copies it into the live system, and
    /// runs the installer with it. `label` names the answers file and the logs.
    fn install(&mut self, live: &Guest, disk: &DiskChoice, label: &str) -> Result<(), StepError> {
        self.run_installer(live, disk, label)??;
        Ok(())
    }

    /// Like `install`, but returns how the installer ended instead of failing when it failed.
    /// Its output and its own log are in the layer either way.
    fn run_installer(
        &mut self,
        live: &Guest,
        disk: &DiskChoice,
        label: &str,
    ) -> Result<Result<(), SshError>, StepError> {
        let mut text = answers_file::answers_file(disk, &self.public_key, self.boot_answers());
        if self.wifi {
            text.push_str(&answers_file::network(WIFI_SSID, WIFI_PASSPHRASE));
        }
        let answers = self.write(&format!("answers-{label}.toml"), &text)?;
        live.copy_to(&answers, LIVE_ANSWERS)?;
        self.copy_binaries(live)?;
        println!("vm: running the installer with {}", answers.display());
        let result = live.run_logged(
            &installer_command(),
            &self.log(&format!("installer-{label}")),
        );
        // The installer's own log holds more than its output, and helps most after a failure.
        if let Err(error) = live.copy_from(LIVE_LOG, &self.log(&format!("installer-{label}-file")))
        {
            eprintln!("vm: could not copy {LIVE_LOG}: {error}");
        }
        Ok(result)
    }

    /// Checks that the installers built from the working tree run with the live system's C
    /// library, then puts them in place of the copies on the stick, and replaces the stick's
    /// InayOS repository with one built from the same binaries.
    ///
    /// The Sway session of the stick runs the installer's screens from its place, and Linux
    /// refuses a write to a running program. So each binary goes to a file next to its place
    /// first, and a rename replaces the old one, which leaves a running copy untouched.
    fn copy_binaries(&self, live: &Guest) -> Result<(), StepError> {
        binary::check_glibc(live, &self.binaries)?;
        for binary in &self.binaries {
            let Some(place) = live_place(binary.executable) else {
                continue;
            };
            let staged = format!("{place}.new");
            let copy_error = |error| StepError::Copy {
                package: binary.package,
                error,
            };
            live.copy_to(&binary.local, &staged).map_err(copy_error)?;
            live.run(&format!("chmod 755 {staged} && mv -f {staged} {place}"))
                .map_err(copy_error)?;
        }
        let built = crate::packages::build_repository(
            &self.repository,
            &self.binaries,
            &self.layer.dir().join("packages"),
            1,
        )?;
        let copy_error = |error| StepError::Copy {
            package: "the InayOS repository",
            error,
        };
        let staged = format!("{LIVE_REPOSITORY}.new");
        live.run(&format!("rm -rf {staged}")).map_err(copy_error)?;
        live.copy_dir_to(&built.folder, &staged)
            .map_err(copy_error)?;
        live.run(&format!(
            "rm -rf {LIVE_REPOSITORY} && mv {staged} {LIVE_REPOSITORY}"
        ))
        .map_err(copy_error)?;
        Ok(())
    }

    /// Runs `command`, which powers the guest off, and waits until QEMU stops.
    fn power_off(&mut self, guest: &Guest, command: &str) -> Result<(), StepError> {
        println!("vm: powering off");
        self.power_off_within(guest, command, POWER_OFF_TIMEOUT)
    }

    /// Runs `command`, which ends with the guest off, and waits up to `timeout` until QEMU
    /// stops.
    fn power_off_within(
        &mut self,
        guest: &Guest,
        command: &str,
        timeout: Duration,
    ) -> Result<(), StepError> {
        // The connection may drop while the guest goes down, so only the power-off counts.
        let _ = guest.run(command);
        let deadline = Instant::now() + timeout;
        loop {
            match self.vm().check_running() {
                Ok(()) => {}
                Err(VmError::Exited { .. }) => break,
                Err(error) => return Err(error.into()),
            }
            if Instant::now() >= deadline {
                return Err(StepError::NoPowerOff(timeout));
            }
            thread::sleep(POLL);
        }
        self.vm = None;
        Ok(())
    }

    /// The checks of a finished desktop: the login screen with the on-screen keyboard, then a
    /// login through QMP, the user services, plasmashell and the panels of the default layout.
    fn check_desktop(&mut self, user: &Guest) -> Result<(), StepError> {
        println!("vm: waiting for the login screen with Axidev OSK");
        self.wait_until(
            "plasmalogin.service is active with an Axidev OSK process",
            LOGIN_SCREEN_TIMEOUT,
            || {
                run_succeeds(
                    user,
                    // The bracket keeps the pattern from matching the shell that runs this command.
                    "systemctl is-active --quiet plasmalogin.service && pgrep -f '[a]xidev-osk'",
                )
            },
        )?;
        thread::sleep(LOGIN_SCREEN_SETTLE);
        self.screenshot("login-screen.png")?;

        let mut attempt = 0;
        loop {
            attempt += 1;
            let mut qmp = self.vm().qmp()?;
            if attempt > 1 {
                // A session that started just after the wait gave up needs no second password.
                if run_succeeds(user, &format!("pgrep -u {GUEST_USER} -x plasmashell"))?.is_ok() {
                    break;
                }
                // Keys of the first attempt that did reach the field are cleared first.
                println!("vm: clearing the password field");
                qmp.send_keys(&["ctrl", "a"])?;
                qmp.send_keys(&["backspace"])?;
            }
            println!("vm: typing the password at the login screen");
            qmp.type_text(&format!("{GUEST_PASSWORD}\n"))?;
            drop(qmp);
            match self.wait_until("plasmashell runs for the user", SESSION_TIMEOUT, || {
                run_succeeds(user, &format!("pgrep -u {GUEST_USER} -x plasmashell"))
            }) {
                Ok(()) => break,
                Err(error) if attempt >= LOGIN_ATTEMPTS => return Err(error),
                Err(_) => {}
            }
        }

        println!("vm: checking the Kanata and Handy user services");
        self.wait_until(
            "the user services inayos-kanata-tray, inayos-kanata and inayos-handy are active",
            DESKTOP_TIMEOUT,
            || {
                run_succeeds(
                    user,
                    "systemctl --user is-active --quiet inayos-kanata-tray.service inayos-kanata.service inayos-handy.service",
                )
            },
        )?;

        // Rootless Docker is enabled at install, when no user session runs, and must start
        // with the first session.
        println!("vm: checking rootless Docker");
        self.wait_until(
            "the user's docker.service is active and docker info reports rootless",
            DESKTOP_TIMEOUT,
            || {
                run_succeeds(
                    user,
                    "systemctl --user is-active --quiet docker.service && docker info --format '{{json .SecurityOptions}}' | grep -q rootless",
                )
            },
        )?;

        println!("vm: checking that PipeWire plays and records sound");
        self.wait_until(
            "PipeWire has a default output and a default microphone",
            DESKTOP_TIMEOUT,
            || {
                run_succeeds(
                    user,
                    "wpctl inspect @DEFAULT_AUDIO_SINK@ >/dev/null && wpctl inspect @DEFAULT_AUDIO_SOURCE@ >/dev/null",
                )
            },
        )?;
        // Handy dictates from the default microphone, so one second of recording must arrive.
        let recorded = user.run(
            "rm -f /tmp/inayos-microphone.wav; \
             timeout 2 pw-record --rate 16000 --channels 1 /tmp/inayos-microphone.wav || true; \
             stat -c %s /tmp/inayos-microphone.wav",
        )?;
        let bytes: u64 = recorded.trim().parse().unwrap_or(0);
        if bytes < 16_000 {
            return Err(StepError::Check(format!(
                "two seconds of recording from the default microphone gave {bytes} bytes, less than half a second of sound"
            )));
        }

        println!("vm: checking the panels of the default layout");
        let appletsrc_copy = self
            .layer
            .dir()
            .join("plasma-org.kde.plasma.desktop-appletsrc");
        self.wait_until(
            "the panels of the default layout exist",
            DESKTOP_TIMEOUT,
            || {
                let text = match user.run("cat ~/.config/plasma-org.kde.plasma.desktop-appletsrc") {
                    Ok(text) => text,
                    Err(SshError::Failed { stderr, .. }) => return Ok(Err(stderr)),
                    Err(error) => return Err(error.into()),
                };
                fs::write(&appletsrc_copy, &text)
                    .map_err(|error| StepError::Io(appletsrc_copy.clone(), error))?;
                Ok(match checks::missing_layout(&checks::panels(&text)) {
                    None => Ok(()),
                    Some(missing) => Err(missing),
                })
            },
        )?;
        self.screenshot("desktop.png")?;
        println!("vm: the desktop is finished");
        Ok(())
    }

    /// The checks of the shrink scenario: the home files survived with their owner, whose uid
    /// and gid the new user has; the partitions are the EFI partition, then the old ext4
    /// partition as home, then the Btrfs system; the top level of the home partition holds only
    /// `lost+found` and the home folder; and the EFI partition is the old one, not formatted,
    /// without the old system's boot files, and with the files it must keep unchanged.
    fn check_shrunk_disk(
        &mut self,
        user: &Guest,
        checksums: &Path,
        efi_checksums: &Path,
        efi_uuid: &str,
    ) -> Result<(), StepError> {
        println!("vm: checking the home files that the old partition held");
        user.copy_to(checksums, "/tmp/home-checksums.txt")?;
        user.run("cd /home && sha256sum --quiet --check /tmp/home-checksums.txt")
            .map_err(|error| StepError::Check(format!("the home files changed: {error}")))?;
        let foreign = user.run(&format!(
            "find ~/Documents/inayos-test ~/Pictures/inayos-test ! -user {GUEST_USER}"
        ))?;
        if !foreign.trim().is_empty() {
            return Err(StepError::Check(format!(
                "these home files are not owned by {GUEST_USER}: {foreign}"
            )));
        }
        let ids = user.run("id -u && id -g && stat -c '%u %g' ~/Documents/inayos-test/note.txt")?;
        let expected = format!("{OLD_USER_ID}\n{OLD_USER_ID}\n{OLD_USER_ID} {OLD_USER_ID}\n");
        if ids != expected {
            return Err(StepError::Check(format!(
                "{GUEST_USER} and the kept files should have uid and gid {OLD_USER_ID}, but uid, gid and the files' owner are {ids:?}"
            )));
        }
        // The old system's folders are gone; the hibernation module adds the swap file.
        let top_level = user.run("ls -A1 /home")?;
        if top_level != format!("lost+found\n{SWAP_FILE}\n{GUEST_USER}\n") {
            return Err(StepError::Check(format!(
                "the top level of the home partition should hold only lost+found, {SWAP_FILE} and {GUEST_USER}, but holds:\n{top_level}"
            )));
        }
        let mounted_efi_uuid = user.run("findmnt -no UUID /efi")?;
        if mounted_efi_uuid.trim() != efi_uuid {
            return Err(StepError::Check(format!(
                "/efi has filesystem UUID {:?}, not the old EFI partition's {efi_uuid:?}: it was formatted",
                mounted_efi_uuid.trim()
            )));
        }

        let listing = user.run(&format!(
            "for partition in /sys/class/block/{name}[0-9]*; do name=${{partition##*/}}; \
             printf '%s %s %s\\n' \"$(cat \"$partition/start\")\" \"$name\" \"$(lsblk -dnro FSTYPE /dev/$name)\"; done",
            name = DEVICE.trim_start_matches("/dev/")
        ))?;
        let order = checks::partition_order(&listing);
        if order != ["vfat", "ext4", "btrfs"] {
            return Err(StepError::Check(format!(
                "the partitions are {order:?} on the disk, not vfat, ext4, btrfs:\n{listing}"
            )));
        }
        let mounts = user.run("findmnt -no FSTYPE / && findmnt -no FSTYPE /home")?;
        if mounts != "btrfs\next4\n" {
            return Err(StepError::Check(format!(
                "/ and /home are {mounts:?}, not Btrfs and ext4"
            )));
        }
        let old_boot_files = user.run(&format!(
            "printf '%s\\n' '{GUEST_PASSWORD}' | sudo -S -p '' find /efi -maxdepth 1 \
             \\( -name 'vmlinuz-*' -o -name 'initramfs-*.img' -o -name '*-ucode.img' \\)"
        ))?;
        if !old_boot_files.trim().is_empty() {
            return Err(StepError::Check(format!(
                "the old system's boot files are still on the EFI partition: {old_boot_files}"
            )));
        }
        // The firmware reads Lenovo's BIOS self-healing image back from the EFI partition.
        user.copy_to(efi_checksums, "/tmp/efi-checksums.txt")?;
        user.run(&format!(
            "printf '%s\\n' '{GUEST_PASSWORD}' | sudo -S -p '' sh -c 'cd /efi && sha256sum --quiet --check /tmp/efi-checksums.txt'"
        ))
        .map_err(|error| {
            StepError::Check(format!("the files the EFI partition must keep changed: {error}"))
        })?;
        println!(
            "vm: the home files and the BIOS self-healing image survived, the old system is gone, and the partitions are in order"
        );
        Ok(())
    }

    /// Calls `check` until it returns `Ok(Ok(()))`, the running guest stops, or `timeout`
    /// passes. `Ok(Err(text))` means not yet, with `text` saying what was seen.
    fn wait_until(
        &mut self,
        what: &str,
        timeout: Duration,
        mut check: impl FnMut() -> Result<Result<(), String>, StepError>,
    ) -> Result<(), StepError> {
        let deadline = Instant::now() + timeout;
        loop {
            self.vm().check_running()?;
            let last = match check()? {
                Ok(()) => return Ok(()),
                Err(last) => last,
            };
            if Instant::now() >= deadline {
                return Err(StepError::NotReached {
                    what: format!("not reached: {what}"),
                    timeout,
                    last: (!last.is_empty()).then_some(last),
                });
            }
            thread::sleep(POLL);
        }
    }

    fn screenshot(&mut self, name: &str) -> Result<(), StepError> {
        let path = self.layer.dir().join(name);
        self.vm().qmp()?.screendump(&path)?;
        println!("vm: saved {}", path.display());
        Ok(())
    }

    fn write(&self, name: &str, text: &str) -> Result<PathBuf, StepError> {
        let path = self.layer.dir().join(name);
        fs::write(&path, text).map_err(|error| StepError::Io(path.clone(), error))?;
        Ok(path)
    }

    fn log(&self, name: &str) -> PathBuf {
        self.layer.dir().join("logs").join(format!("{name}.log"))
    }
}

/// Replaces the folder `last_pass` with a copy of the PNG screenshots at the top of `layer`.
fn keep_screenshots(layer: &Path, last_pass: &Path) -> io::Result<()> {
    match fs::remove_dir_all(last_pass) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    fs::create_dir_all(last_pass)?;
    for entry in fs::read_dir(layer)? {
        let path = entry?.path();
        if path.is_file() && path.extension().is_some_and(|extension| extension == "png") {
            let name = path.file_name().expect("a listed file has a name");
            fs::copy(&path, last_pass.join(name))?;
        }
    }
    Ok(())
}

/// Runs `remote` as a check that has not passed yet when it fails in the guest.
/// What `panels.js` prints when Plasma has `screens` screens and each of the screens
/// `0..panel_screens` has one top bar and one dock.
fn expected_panels(screens: u8, panel_screens: u8) -> String {
    let mut panels: Vec<String> = (0..panel_screens)
        .flat_map(|screen| [format!("{screen}:dock"), format!("{screen}:top")])
        .collect();
    panels.sort();
    format!("screens={screens} {}", panels.join(" "))
}

fn run_succeeds(guest: &Guest, remote: &str) -> Result<Result<(), String>, StepError> {
    match guest.run(remote) {
        Ok(_) => Ok(Ok(())),
        Err(SshError::Failed { stderr, .. }) => Ok(Err(stderr)),
        Err(error) => Err(error.into()),
    }
}

/// Where the USB stick image keeps the program `executable`, as test/vm/usb/build-iso.sh places
/// it, or `None` for a program that only the stick's InayOS repository holds.
fn live_place(executable: &str) -> Option<&'static str> {
    match executable {
        "inayos-installer-iso" => Some("/usr/local/bin/inayos-installer-iso"),
        "inayos-rollback" => Some("/usr/local/bin/inayos-rollback"),
        "inayos-setup" => Some("/usr/local/lib/inayos/inayos-setup"),
        _ => None,
    }
}

/// Where the USB stick image keeps the local InayOS repository.
const LIVE_REPOSITORY: &str = "/usr/local/lib/inayos/repo";

/// The installer command on the live system, which places the InayOS desktop installer of
/// the stick in the new system.
fn installer_command() -> String {
    format!("inayos-installer-iso --answers {LIVE_ANSWERS}")
}

/// Powers the installed system off as the new user, who needs the password for sudo.
fn user_power_off() -> String {
    sudo("systemctl poweroff")
}

/// Runs `command` as root through sudo, as the new user, who needs the password for it.
/// The hibernation swap file at the top level of the home partition.
const SWAP_FILE: &str = "swapfile";

fn sudo(command: &str) -> String {
    format!("printf '%s\\n' '{GUEST_PASSWORD}' | sudo -S -p '' {command}")
}
