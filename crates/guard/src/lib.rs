//! The InayOS boot guard. After each change to the boot files it checks what the machine
//! will start, copies it to the EFI system partition, and writes the two entries of
//! systemd-boot: this system, with a number of tries, and the previous system, from the
//! last snapshot taken before a pacman transaction. A failed check or used-up tries start
//! the previous system. At each boot it checks the kernel's lockdown mode and, on an
//! encrypted system, binds the TPM2 slots to PCR 7 again after the installer or a firmware
//! update left a temporary slot.
//!
//! Every program it runs and every file it reads or writes goes through `System`.
#![cfg(unix)]
pub mod boot_files;
pub mod checks;
pub mod encryption;
pub mod entries;
pub mod program;
pub mod screen;
pub mod snapshots;
pub mod status;
pub mod system;
mod time;
pub mod uki;

#[cfg(test)]
mod fake;

use std::path::{Path, PathBuf};

use boot_files::BootFiles;
use encryption::Volume;
use entries::Starts;
use snapshots::PreviousSystem;
use status::{Check, CheckResult, Status};
use system::{System, read_text};

const CMDLINE: &str = "/proc/cmdline";
/// The kernel's id of the running boot, which changes at every start.
const BOOT_ID: &str = "/proc/sys/kernel/random/boot_id";
/// Where `rebind` keeps the recovery key while it binds the volumes: a file in memory,
/// readable by root alone, removed as soon as the volumes are bound.
const KEY_FILE: &str = "/run/inayos-boot-guard/recovery-key";

/// What the person needs to know on a system started from a snapshot.
const FROM_SNAPSHOT: &str = "this is InayOS from before the last update. Your files are the current ones, but anything installed or changed in the system now is gone at the next restart";

/// The guard's own failures, which stop it before it records a result. A failed check is
/// not one of them: it is part of the result.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "no systemd-boot configuration was found at loader/loader.conf under /efi, /boot/efi or /boot"
    )]
    NoLoader,
    #[error("could not read {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("could not write {path}: {source}")]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("could not read the recovery key: {source}")]
    Ask { source: std::io::Error },
    #[error("the status record is not valid: {source}")]
    Status { source: serde_json::Error },
}

/// What `check_update` did.
#[derive(Debug, PartialEq, Eq)]
pub enum UpdateOutcome {
    Checked(UpdateReport),
    /// The system started from a snapshot, so /boot and /.snapshots show the snapshot and
    /// not the files on the system subvolume. Nothing was checked, written or recorded.
    FromSnapshot,
}

/// What `check_update` found and wrote.
#[derive(Debug, PartialEq, Eq)]
pub struct UpdateReport {
    pub failures: Vec<String>,
    /// What the guard could not use or do that is not a failure of the normal entry, such
    /// as a snapshot that cannot start.
    pub notes: Vec<String>,
    /// The snapshot number of the previous system, when one can start.
    pub previous: Option<u32>,
    /// Whether the previous system starts from now on, because a check failed.
    pub starts_previous: bool,
}

/// The kernel options to start a snapshot with: those of `/etc/kernel/cmdline`, or those
/// this system started with when that file names no root that can start.
fn snapshot_options(
    system: &dyn System,
    running: &str,
    volumes: Option<&[Volume]>,
) -> Option<String> {
    [
        uki::kernel_cmdline(system).ok(),
        Some(running.trim().to_owned()),
    ]
    .into_iter()
    .flatten()
    .find(|options| match volumes {
        Some(volumes) => uki::root_failure(options, "", volumes).is_none(),
        None => boot_files::option_value(options, "root").is_some(),
    })
}

/// Checks the boot files, copies them to the EFI system partition, writes the entries of
/// systemd-boot, and records the result. The previous system's entry is written first, so
/// the machine has a way back before its normal entry changes.
///
/// The previous system is the newest "pre" snapshot that passes its own checks. While this
/// system has not started since its last change, the snapshot already in use comes first:
/// a newer one holds the same untried system. On an encrypted system the guard builds a
/// unified kernel image for the snapshot, and signs it when Secure Boot is on.
///
/// `changed` says that the system changed since the last check, even when what its entry
/// starts did not: a new graphics driver can leave a system without a screen as a new kernel
/// can. A changed system gets new tries.
pub fn check_update(system: &dyn System, changed: bool) -> Result<UpdateOutcome, Error> {
    let running = read_text(system, Path::new(CMDLINE)).unwrap_or_default();
    if checks::booted_from_snapshot(&running) {
        return Ok(UpdateOutcome::FromSnapshot);
    }
    let boot = boot_files::find(system)?;
    let volumes = encryption::volumes(system)?;
    let volumes = volumes.as_deref();
    let signed = checks::secure_boot_enforced(system);
    let folder = boot.esp.join(entries::FOLDER);
    let files = system.list(&folder).unwrap_or_default();
    let current = entries::find(&files, entries::NORMAL);
    let tried = current.iter().any(|entry| entry.tries.is_none());
    let in_use = entries::find(&files, entries::PREVIOUS)
        .first()
        .and_then(|entry| read_text(system, &folder.join(&entry.file)).ok())
        .and_then(|text| entries::snapshot_of(&text));

    let mut candidates = snapshots::candidates(system);
    if !tried {
        candidates.sort_by_key(|candidate| Some(candidate.number) != in_use);
    }
    let options = snapshot_options(system, &running, volumes);
    let mut notes = Vec::new();
    let previous = candidates.into_iter().find_map(|candidate| {
        match previous_starts(
            system,
            &boot,
            volumes,
            &candidate,
            options.as_deref(),
            signed,
        ) {
            Ok(starts) => Some((candidate, starts)),
            Err(reason) => {
                notes.push(format!(
                    "snapshot {} cannot start, so it is not the previous system: {reason}",
                    candidate.number
                ));
                None
            }
        }
    });

    let mut failures: Vec<String> = checks::loader_failure(&boot).into_iter().collect();
    if signed {
        let mut signed_files: Vec<PathBuf> = boot.loader.iter().cloned().collect();
        match volumes {
            None => signed_files.extend(boot.kernel.iter().map(|kernel| kernel.image.clone())),
            Some(_) => signed_files.push(boot.esp.join(uki::NORMAL)),
        }
        failures.extend(checks::signature_failures(system, &signed_files));
    }
    failures.extend(checks::kernel_failures(system, boot.kernel.as_ref()));
    let normal = normal_starts(system, &boot, volumes, &mut failures);

    let mut used = Vec::new();
    let text = previous.as_ref().map(|(previous, starts)| {
        let title = format!("InayOS before the last update ({})", previous.description);
        entries::render(entries::PREVIOUS, &title, Some(previous.number), starts)
    });
    let file = format!("{}.conf", entries::PREVIOUS);
    let entry = text.as_deref().map(|text| (file.as_str(), text));
    replace_entry(system, &folder, &files, entries::PREVIOUS, entry)?;
    used.extend(text.iter().flat_map(|text| entries::files_of(text)));

    let current = current.first();
    let current_text = current.and_then(|entry| read_text(system, &folder.join(&entry.file)).ok());
    // A system that cannot be copied keeps its earlier entry, without tries.
    let text = normal
        .map(|starts| entries::render(entries::NORMAL, "InayOS", None, &starts))
        .or_else(|| current_text.clone());
    if let Some(text) = &text {
        let unchanged = current.filter(|_| !changed && current_text.as_ref() == Some(text));
        let file = entries::normal_file(failures.is_empty(), previous.is_some(), unchanged);
        replace_entry(
            system,
            &folder,
            &files,
            entries::NORMAL,
            Some((&file, text)),
        )?;
        used.extend(entries::files_of(text));
    }
    boot_files::remove_unused(system, &boot.esp, &used);

    let previous = previous.map(|(previous, _)| previous.number);
    if let Some(number) = previous
        && let Err(note) = snapshots::keep(system, number)
    {
        notes.push(note);
    }
    let starts_previous = !failures.is_empty() && previous.is_some();
    let mut result = CheckResult::new(system.now(), failures.clone());
    result.previous_system_default = Some(starts_previous);
    status::record(system, Check::Update, result)?;
    Ok(UpdateOutcome::Checked(UpdateReport {
        failures,
        notes,
        previous,
        starts_previous,
    }))
}

/// Makes `entry`, a file name and its text, the only file of the entry `name` in `folder`,
/// or removes every file of it for None. `files` are the names in the folder.
fn replace_entry(
    system: &dyn System,
    folder: &Path,
    files: &[String],
    name: &str,
    entry: Option<(&str, &str)>,
) -> Result<(), Error> {
    if let Some((file, text)) = entry {
        let path = folder.join(file);
        if read_text(system, &path).ok().as_deref() != Some(text) {
            system
                .create_dir_all(folder)
                .and_then(|()| system.write_atomic(&path, text.as_bytes(), 0o644))
                .map_err(|source| Error::Write { path, source })?;
        }
    }
    for old in entries::find(files, name) {
        if entry.is_some_and(|(file, _)| file == old.file) {
            continue;
        }
        let path = folder.join(&old.file);
        system
            .remove_file(&path)
            .map_err(|source| Error::Write { path, source })?;
    }
    Ok(())
}

/// Checks this system's root and image, and puts what its entry starts on the EFI system
/// partition. Adds each failure to `failures`. None when there is nothing to start.
fn normal_starts(
    system: &dyn System,
    boot: &BootFiles,
    volumes: Option<&[Volume]>,
    failures: &mut Vec<String>,
) -> Option<Starts> {
    if let Some(volumes) = volumes {
        let image = boot.esp.join(uki::NORMAL);
        failures.extend(uki::normal_failures(system, &image, volumes));
        let content = system.read(&image).ok()?;
        return Some(Starts::Image {
            image: uki::NORMAL.into(),
            content: boot_files::short_sum(&content),
        });
    }
    let kernel = boot.kernel.as_ref()?;
    let starts = uki::kernel_cmdline(system).and_then(|options| {
        failures.extend(checks::root_failure(system, &options));
        Ok(Starts::Kernel {
            kernel: boot_files::copy(system, &boot.esp, &kernel.image)?,
            initrds: vec![boot_files::copy(system, &boot.esp, &kernel.initramfs)?],
            options,
        })
    });
    starts.map_err(|failure| failures.push(failure)).ok()
}

/// Checks the snapshot `candidate` and puts what its entry starts on the EFI system
/// partition: copies of its kernel and boot images, or on an encrypted system the unified
/// kernel image the guard builds for it. Returns why it cannot start.
fn previous_starts(
    system: &dyn System,
    boot: &BootFiles,
    volumes: Option<&[Volume]>,
    candidate: &PreviousSystem,
    options: Option<&str>,
    signed: bool,
) -> Result<Starts, String> {
    // On an encrypted system the snapshot's kernel goes into an image the guard signs, so
    // its own signature does not matter.
    let failures = checks::snapshot_failures(system, candidate, signed && volumes.is_none());
    if !failures.is_empty() {
        return Err(failures.join("; "));
    }
    let options = options.ok_or_else(|| {
        format!(
            "neither {} nor {CMDLINE} names a root that can start",
            uki::KERNEL_CMDLINE
        )
    })?;
    if volumes.is_some() {
        let image = boot.esp.join(uki::PREVIOUS);
        uki::build_previous(system, candidate, options, &image, signed)?;
        let content = system
            .read(&image)
            .map_err(|error| format!("{} cannot be read: {error}", image.display()))?;
        return Ok(Starts::Image {
            image: uki::PREVIOUS.into(),
            content: boot_files::short_sum(&content),
        });
    }
    let options = entries::previous_cmdline(candidate, options)
        .ok_or_else(|| format!("{} has no root= option", uki::KERNEL_CMDLINE))?;
    let copy = |source: &Path| boot_files::copy(system, &boot.esp, source);
    let mut initrds = Vec::new();
    for source in candidate.microcode_paths() {
        initrds.push(copy(&source)?);
    }
    initrds.push(copy(&candidate.initramfs_path())?);
    Ok(Starts::Kernel {
        kernel: copy(&candidate.kernel_path())?,
        initrds,
        options,
    })
}

/// Checks the system that just started and records the result: on a normal entry, the
/// kernel must not lock itself down unless its options ask for it, because lockdown turns
/// off hibernation. On an encrypted
/// system started from a normal entry, each volume with a temporary TPM2 slot gets a new
/// slot bound to PCR 7 in place of its earlier TPM2 slots, when Secure Boot is in the
/// state the machine was set up with and no firmware update was prepared during this
/// boot. Then every TPM2 slot is tested, and a volume that no slot opens is a failure.
/// A system started from a snapshot is not checked: its result says that this is the
/// previous system, so the desktop shows it.
pub fn check_boot(system: &dyn System) -> Result<CheckResult, Error> {
    check_boot_after(system, encryption::TpmReport::default())
}

/// `check_boot`, with the changes and failures of a step that ran just before it.
fn check_boot_after(
    system: &dyn System,
    before: encryption::TpmReport,
) -> Result<CheckResult, Error> {
    let cmdline_path = Path::new(CMDLINE);
    let cmdline = read_text(system, cmdline_path).map_err(|source| Error::Read {
        path: cmdline_path.to_owned(),
        source,
    })?;
    let mut failures = before.failures;
    let mut changes = before.changes;
    let mut tpm = encryption::TpmReport::default();
    let mut firmware_used = false;
    if checks::booted_from_snapshot(&cmdline) {
        failures.push(FROM_SNAPSHOT.to_owned());
    } else {
        // Without the file, the kernel has no lockdown support and never locks down.
        if boot_files::option_value(&cmdline, "lockdown").is_none()
            && let Ok(text) = read_text(system, Path::new(checks::LOCKDOWN))
        {
            match checks::lockdown_mode(&text) {
                Some("none") => {}
                Some(mode) => failures.push(format!(
                    "the kernel runs in lockdown mode \"{mode}\", which turns off hibernation"
                )),
                None => failures.push(format!(
                    "{} does not say which lockdown mode the kernel uses",
                    checks::LOCKDOWN
                )),
            }
        }
        if let Some(volumes) = encryption::volumes(system)? {
            let mismatch = checks::secure_boot_mismatch(system);
            let prepared_now = firmware_prepared_this_boot(system);
            let hold = match (&mismatch, prepared_now) {
                (Some(reason), _) => encryption::Hold::SecureBoot(reason),
                (None, true) => encryption::Hold::FirmwareUpdate,
                (None, false) => encryption::Hold::None,
            };
            tpm = encryption::bind_to_pcr7(system, &volumes, hold);
            // A preparation from an earlier boot is over: this boot used its temporary
            // slots, or the boot's own result now says why they stay.
            firmware_used = !prepared_now;
        }
    }
    failures.extend(tpm.failures);
    changes.extend(tpm.changes);
    let mut result = CheckResult::new(system.now(), failures);
    result.tpm = tpm.state;
    result.changes = changes;
    result.notes = tpm.notes;
    let recorded = result.clone();
    status::record_with(system, |status| {
        let status = status.with(Check::Boot, recorded);
        if firmware_used {
            status.without_firmware()
        } else {
            status
        }
    })?;
    Ok(result)
}

/// The id of the running boot, or None when the kernel does not give it.
fn boot_id(system: &dyn System) -> Option<String> {
    read_text(system, Path::new(BOOT_ID))
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|id| !id.is_empty())
}

/// Whether `inayos-before-firmware-update` ran during this boot.
fn firmware_prepared_this_boot(system: &dyn System) -> bool {
    let Some(now) = boot_id(system) else {
        return false;
    };
    status::read(system)
        .ok()
        .flatten()
        .and_then(|status| status.firmware)
        .and_then(|firmware| firmware.boot_id)
        .is_some_and(|id| id == now)
}

/// Before a firmware or Secure Boot database update, which changes PCR 7: on an encrypted
/// system, adds a temporary TPM2 slot bound to no PCR to each volume that has none, and
/// records the result with the id of this boot. The next boot's `check-boot` binds the
/// volumes to PCR 7 again. None on a system that is not encrypted, where nothing is done
/// or recorded.
pub fn prepare_firmware_update(system: &dyn System) -> Result<Option<CheckResult>, Error> {
    let Some(volumes) = encryption::volumes(system)? else {
        return Ok(None);
    };
    let tpm = encryption::add_temporary_slots(system, &volumes);
    let mut result = CheckResult::new(system.now(), tpm.failures);
    result.tpm = tpm.state;
    result.changes = tpm.changes;
    result.boot_id = boot_id(system);
    status::record(system, Check::Firmware, result.clone())?;
    Ok(Some(result))
}

/// What `rebind` did.
#[derive(Debug, PartialEq, Eq)]
pub enum RebindOutcome {
    /// The system is not encrypted.
    NotEncrypted,
    /// Every volume opens with a TPM2 slot on this boot, so nothing was asked or changed.
    AlreadyBound,
    /// Nothing was asked or changed, for the reason given.
    Refused(String),
    /// The volumes were bound again, and `check-boot` ran after it: its recorded result.
    Rebound(CheckResult),
}

/// Binds the TPM to PCR 7 again on each volume that no TPM2 slot opens on this boot, such
/// as after the TPM was cleared: asks once for the recovery key, enrolls a slot bound to
/// PCR 7 with it on each such volume, wipes their dead TPM2 slots, then runs `check-boot`
/// and records its result. It refuses on a system started from a snapshot, and when
/// Secure Boot is not in the state the machine was set up with, because the new slots
/// would then open the volumes only in that wrong state.
pub fn rebind(system: &dyn System) -> Result<RebindOutcome, Error> {
    let Some(volumes) = encryption::volumes(system)? else {
        return Ok(RebindOutcome::NotEncrypted);
    };
    let cmdline = read_text(system, Path::new(CMDLINE)).unwrap_or_default();
    if checks::booted_from_snapshot(&cmdline) {
        return Ok(RebindOutcome::Refused(
            "this system started from a snapshot; start the normal entry first".to_owned(),
        ));
    }
    if let Some(reason) = checks::secure_boot_mismatch(system) {
        return Ok(RebindOutcome::Refused(format!(
            "{reason}; turn Secure Boot back on in the firmware settings first"
        )));
    }
    let unbound = match encryption::unbound(system, &volumes) {
        Ok(unbound) => unbound,
        Err(failures) => return Ok(RebindOutcome::Refused(failures.join("; "))),
    };
    if unbound.is_empty() {
        return Ok(RebindOutcome::AlreadyBound);
    }
    let key = system
        .ask_secret("Recovery key of the disk:")
        .map_err(|source| Error::Ask { source })?;
    let key_file = Path::new(KEY_FILE);
    let parent = key_file.parent().unwrap_or(Path::new("/run"));
    system
        .create_dir_all(parent)
        .and_then(|()| system.write_atomic(key_file, key.trim_end().as_bytes(), 0o600))
        .map_err(|source| Error::Write {
            path: key_file.to_owned(),
            source,
        })?;
    let report = encryption::rebind(system, &unbound, key_file);
    system
        .remove_file(key_file)
        .map_err(|source| Error::Write {
            path: key_file.to_owned(),
            source,
        })?;
    check_boot_after(system, report).map(RebindOutcome::Rebound)
}

/// The last recorded status, or None when no check has run yet.
pub fn status(system: &dyn System) -> Result<Option<Status>, Error> {
    status::read(system)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeSystem, exit, kernel_image, ok};

    const VERSION: &str = "7.3.4-arch1-2";
    const OPTIONS: &str = "root=UUID=abc rw rootflags=subvol=@ quiet";
    const LOADER: &str = "/efi/EFI/systemd/systemd-bootx64.efi";

    fn listing(with_modules: bool) -> String {
        let mut text =
            format!("usr/lib/modules/{VERSION}/\nusr/lib/modules/{VERSION}/modules.dep\n");
        if with_modules {
            text.push_str(&format!(
                "usr/lib/modules/{VERSION}/kernel/drivers/block/virtio_blk.ko.zst\n"
            ));
        }
        text
    }

    fn verified(file: &str, signed: i8) -> String {
        format!("[\n  {{\n    \"file_name\": \"{file}\",\n    \"is_signed\": {signed}\n  }}\n]\n")
    }

    /// An installed InayOS: systemd-boot on /efi, one kernel, a pre snapshot taken before
    /// the last pacman transaction, and Secure Boot off.
    fn machine() -> FakeSystem {
        let system = FakeSystem::default();
        system.file("/efi/loader/loader.conf", b"timeout 0\n");
        system.file(LOADER, b"MZ");
        system.file("/boot/vmlinuz-linux", &kernel_image(VERSION));
        system.file("/boot/initramfs-linux.img", b"cpio");
        system.file(uki::KERNEL_CMDLINE, format!("{OPTIONS}\n").as_bytes());
        system.file("/dev/disk/by-uuid/abc", b"");
        snapshot(&system, 7, true);
        system.file(checks::SECURE_BOOT_VARIABLE, &[6, 0, 0, 0, 0]);
        system.respond("lsinitcpio /boot/initramfs-linux.img", ok(&listing(true)));
        system
    }

    /// A pre snapshot whose boot image holds the kernel's modules, or not.
    fn snapshot(system: &FakeSystem, number: u32, with_modules: bool) {
        system.file(
            &format!("/.snapshots/{number}/info.xml"),
            format!("<snapshot><type>pre</type><num>{number}</num><description>pacman -Syu</description></snapshot>").as_bytes(),
        );
        let boot = format!("/.snapshots/{number}/snapshot/boot");
        system.file(&format!("{boot}/vmlinuz-linux"), &kernel_image(VERSION));
        system.file(&format!("{boot}/initramfs-linux.img"), b"cpio");
        system.respond(
            &format!("lsinitcpio {boot}/initramfs-linux.img"),
            ok(&listing(with_modules)),
        );
        system.respond(
            &format!("snapper --no-dbus -c root modify --userdata important=yes {number}"),
            ok(""),
        );
    }

    fn checked(system: &FakeSystem) -> UpdateReport {
        match check_update(system, false).expect("check-update runs") {
            UpdateOutcome::Checked(report) => report,
            UpdateOutcome::FromSnapshot => panic!("the machine did not start from a snapshot"),
        }
    }

    /// The names in the entries folder, in the order systemd-boot starts them: an entry
    /// without tries left comes last.
    fn entries(system: &FakeSystem) -> Vec<String> {
        let mut names = system
            .list(Path::new("/efi/loader/entries"))
            .unwrap_or_default();
        names.sort_by_key(|name| (name.contains("+0"), name.contains("previous")));
        names
    }

    fn entry(system: &FakeSystem, file: &str) -> String {
        system
            .text(&format!("/efi/loader/entries/{file}"))
            .unwrap_or_else(|| panic!("no entry {file} in {:?}", entries(system)))
    }

    /// Renames the normal entry as systemd-boot and systemd-bless-boot do.
    fn renamed(system: &FakeSystem, from: &str, to: &str) {
        let folder = Path::new("/efi/loader/entries");
        system
            .rename(&folder.join(from), &folder.join(to))
            .expect("the entry exists");
    }

    /// A changed initramfs, as an update leaves it.
    fn updated(system: &FakeSystem, contents: &[u8]) {
        system.file("/boot/initramfs-linux.img", contents);
    }

    fn signed(system: &FakeSystem, file: &str, signed: i8) {
        system.respond(
            &format!("sbctl verify --json --disable-landlock {file}"),
            ok(&verified(file, signed)),
        );
    }

    #[test]
    fn a_healthy_update_gets_two_tries_and_offers_the_previous_system() {
        let system = machine();
        system.file(status::FAILED_FILE, b"");
        let report = checked(&system);
        assert_eq!(report.failures, Vec::<String>::new());
        assert_eq!(report.previous, Some(7));
        assert_eq!(entries(&system), ["inayos+2.conf", "inayos-previous.conf"]);
        let previous = entry(&system, "inayos-previous.conf");
        assert!(previous.contains(
            "options root=UUID=abc rootflags=subvol=@snapshots/7/snapshot systemd.volatile=overlay rw quiet\n"
        ));
        // Each file an entry names is on the EFI system partition, with the contents of
        // the file it was copied from.
        let normal = entry(&system, "inayos+2.conf");
        for (text, boot) in [
            (&normal, "/boot"),
            (&previous, "/.snapshots/7/snapshot/boot"),
        ] {
            let copies = entries::files_of(text);
            assert_eq!(copies.len(), 2);
            for (copy, source) in copies.iter().zip(["vmlinuz-linux", "initramfs-linux.img"]) {
                assert_eq!(
                    system.read(&Path::new("/efi").join(copy)).expect("copied"),
                    system.read(&Path::new(boot).join(source)).expect("there")
                );
            }
        }
        let status = status(&system).expect("readable").expect("recorded");
        assert!(status.passed);
        assert_eq!(
            status.update.expect("update").previous_system_default,
            Some(false)
        );
        assert!(!system.exists(Path::new(status::FAILED_FILE)));
        // The snapshot the entry boots is kept from snapper's number cleanup.
        assert!(system.ran("snapper --no-dbus -c root modify --userdata important=yes 7"));
    }

    #[test]
    fn a_boot_image_without_modules_starts_the_previous_system() {
        let system = machine();
        system.respond("lsinitcpio /boot/initramfs-linux.img", ok(&listing(false)));
        let report = checked(&system);
        assert_eq!(
            report.failures,
            [format!(
                "/boot/initramfs-linux.img holds no kernel modules of {VERSION}, the version of /boot/vmlinuz-linux"
            )]
        );
        assert!(report.starts_previous);
        assert_eq!(entries(&system), ["inayos-previous.conf", "inayos+0.conf"]);
        let status = status(&system).expect("readable").expect("recorded");
        assert!(!status.passed);
        assert_eq!(status.failures, report.failures);
        assert_eq!(
            status.update.expect("update").previous_system_default,
            Some(true)
        );
        assert!(system.exists(Path::new(status::FAILED_FILE)));
    }

    #[test]
    fn a_system_that_works_stays_confirmed_until_its_boot_files_change() {
        let system = machine();
        checked(&system);
        renamed(&system, "inayos+2.conf", "inayos.conf");
        checked(&system);
        assert_eq!(entries(&system), ["inayos.conf", "inayos-previous.conf"]);

        updated(&system, b"new cpio");
        checked(&system);
        assert_eq!(entries(&system), ["inayos+2.conf", "inayos-previous.conf"]);
        // The copy of the replaced boot image leaves the partition, unless the previous
        // system starts it.
        let copies = system
            .list(Path::new("/efi/EFI/inayos/boot"))
            .expect("copies");
        assert_eq!(copies.len(), 3, "{copies:?}");
    }

    /// An update of the graphics driver or the desktop changes no boot file.
    #[test]
    fn an_update_that_leaves_the_boot_files_alone_gets_new_tries_too() {
        let system = machine();
        checked(&system);
        renamed(&system, "inayos+2.conf", "inayos.conf");
        snapshot(&system, 8, true);
        check_update(&system, true).expect("check-update runs");
        assert_eq!(entries(&system), ["inayos+2.conf", "inayos-previous.conf"]);
        assert!(entry(&system, "inayos-previous.conf").contains("@snapshots/8/snapshot"));
    }

    #[test]
    fn an_update_that_never_started_does_not_become_the_previous_system() {
        let system = machine();
        checked(&system);
        renamed(&system, "inayos+2.conf", "inayos.conf");
        // Snapshot 8 holds the system that works, and the update after it is not started
        // before the next one, whose snapshot 9 holds that update.
        snapshot(&system, 8, true);
        updated(&system, b"first update");
        assert_eq!(checked(&system).previous, Some(8));
        snapshot(&system, 9, true);
        updated(&system, b"second update");
        assert_eq!(checked(&system).previous, Some(8));
        // Once it started, the snapshot before the next update is a system that works.
        renamed(&system, "inayos+2.conf", "inayos.conf");
        snapshot(&system, 10, true);
        updated(&system, b"third update");
        assert_eq!(checked(&system).previous, Some(10));
    }

    #[test]
    fn a_full_efi_partition_starts_the_previous_system() {
        let system = machine();
        checked(&system);
        renamed(&system, "inayos+2.conf", "inayos.conf");
        let before = entry(&system, "inayos.conf");
        updated(&system, b"larger cpio");
        *system.full.borrow_mut() = true;
        let report = checked(&system);
        assert!(
            report.failures[0].starts_with("/boot/initramfs-linux.img cannot be copied to /efi")
        );
        assert_eq!(entries(&system), ["inayos-previous.conf", "inayos+0.conf"]);
        assert_eq!(entry(&system, "inayos+0.conf"), before);
    }

    #[test]
    fn a_snapshot_that_cannot_start_is_never_the_previous_system() {
        // A repair attempt after a broken update: snap-pac took snapshot 9 of the broken
        // system, so the entry keeps booting snapshot 7.
        let system = machine();
        snapshot(&system, 9, false);
        system.respond("lsinitcpio /boot/initramfs-linux.img", ok(&listing(false)));
        let report = checked(&system);
        assert_eq!(report.previous, Some(7));
        assert!(report.starts_previous);
        assert_eq!(report.failures.len(), 1);
        assert!(report.notes[0].starts_with("snapshot 9 cannot start"));
    }

    #[test]
    fn with_secure_boot_on_an_unsigned_kernel_fails_the_update() {
        let system = machine();
        system.file(checks::SECURE_BOOT_VARIABLE, &[6, 0, 0, 0, 1]);
        for file in [LOADER, "/.snapshots/7/snapshot/boot/vmlinuz-linux"] {
            signed(&system, file, 1);
        }
        signed(&system, "/boot/vmlinuz-linux", 0);
        let report = checked(&system);
        assert_eq!(
            report.failures,
            ["/boot/vmlinuz-linux is not signed, so Secure Boot refuses to start it"]
        );
        assert!(report.starts_previous);
    }

    #[test]
    fn the_signed_kernel_of_cachyos_needs_no_signature_of_this_machine() {
        let system = machine();
        system.file(checks::SECURE_BOOT_VARIABLE, &[6, 0, 0, 0, 1]);
        let certificate = "/usr/share/cachyos-eac/cachyos-eac-ca.crt";
        system.file(certificate, b"");
        system.file("/efi/EFI/cachyos-eac/systemd-bootx64.efi", b"MZ");
        let kernel = "vmlinuz-linux-cachyos-eac";
        let initramfs = "initramfs-linux-cachyos-eac.img";
        for boot in ["/boot", "/.snapshots/7/snapshot/boot"] {
            system.file(&format!("{boot}/{kernel}"), &kernel_image(VERSION));
            system.file(&format!("{boot}/{initramfs}"), b"cpio");
            system.respond(
                &format!("lsinitcpio {boot}/{initramfs}"),
                ok(&listing(true)),
            );
            system.respond(
                &format!("sbverify --cert {certificate} {boot}/{kernel}"),
                ok("Signature verification OK"),
            );
        }
        system.respond(
            &format!("sbverify --cert {certificate} /efi/EFI/cachyos-eac/systemd-bootx64.efi"),
            ok("Signature verification OK"),
        );
        let report = checked(&system);
        assert_eq!(report.failures, Vec::<String>::new());
        assert_eq!(report.previous, Some(7));
        assert!(entry(&system, "inayos+2.conf").contains(kernel));
    }

    #[test]
    fn with_secure_boot_on_an_unsigned_snapshot_kernel_only_rules_out_that_snapshot() {
        // The snapshot snap-pac took before sbctl signed the kernel holds an unsigned copy.
        let system = machine();
        system.file(checks::SECURE_BOOT_VARIABLE, &[6, 0, 0, 0, 1]);
        snapshot(&system, 5, true);
        for file in [
            LOADER,
            "/boot/vmlinuz-linux",
            "/.snapshots/5/snapshot/boot/vmlinuz-linux",
        ] {
            signed(&system, file, 1);
        }
        signed(&system, "/.snapshots/7/snapshot/boot/vmlinuz-linux", 0);
        let report = checked(&system);
        assert_eq!(report.failures, Vec::<String>::new());
        assert_eq!(report.previous, Some(5));
        assert!(!report.starts_previous);
        assert!(report.notes[0].starts_with("snapshot 7 cannot start"));
    }

    #[test]
    fn check_update_leaves_everything_alone_on_a_system_started_from_a_snapshot() {
        let system = machine();
        system.file("/efi/loader/entries/inayos+0-2.conf", b"title InayOS\n");
        system.file(status::FAILED_FILE, b"");
        system.file(
            "/proc/cmdline",
            b"root=UUID=abc rootflags=subvol=@snapshots/7/snapshot systemd.volatile=overlay rw\n",
        );
        assert_eq!(
            check_update(&system, true).expect("check-update runs"),
            UpdateOutcome::FromSnapshot
        );
        assert_eq!(entries(&system), ["inayos+0-2.conf"]);
        assert!(system.exists(Path::new(status::FAILED_FILE)));
        assert!(status(&system).expect("readable").is_none());
    }

    #[test]
    fn a_root_disk_that_does_not_exist_fails_the_update() {
        let system = machine();
        system
            .files
            .borrow_mut()
            .remove(Path::new("/dev/disk/by-uuid/abc"));
        system.respond("blkid -U abc", exit(2));
        let report = checked(&system);
        assert_eq!(
            report.failures,
            ["/etc/kernel/cmdline boots root=UUID=abc, a disk that does not exist"]
        );
    }

    #[test]
    fn without_a_snapshot_a_failure_still_starts_this_system() {
        let system = machine();
        system
            .files
            .borrow_mut()
            .retain(|path, _| !path.starts_with("/.snapshots"));
        system.respond("lsinitcpio /boot/initramfs-linux.img", ok(""));
        let report = checked(&system);
        assert_eq!(report.previous, None);
        assert!(!report.starts_previous);
        // Counted tries would restart it for ever.
        assert_eq!(entries(&system), ["inayos.conf"]);
        let status = status(&system).expect("readable").expect("recorded");
        assert_eq!(
            status.update.expect("update").previous_system_default,
            Some(false)
        );
    }

    #[test]
    fn check_boot_fails_on_a_lockdown_that_nobody_asked_for() {
        let system = machine();
        system.file(checks::LOCKDOWN, b"none [integrity] confidentiality\n");
        system.file(
            "/proc/cmdline",
            format!("initrd=\\boot\\initramfs-linux.img {OPTIONS}\n").as_bytes(),
        );
        let result = check_boot(&system).expect("check-boot runs");
        assert!(!result.passed);
        let status = status(&system).expect("readable").expect("recorded");
        assert_eq!(status.boot, Some(result));

        system.file(
            "/proc/cmdline",
            format!("{OPTIONS} lockdown=integrity\n").as_bytes(),
        );
        assert!(check_boot(&system).expect("check-boot runs").passed);
    }

    #[test]
    fn a_start_of_the_previous_system_is_reported() {
        let system = machine();
        system.file(
            "/proc/cmdline",
            b"root=UUID=abc rootflags=subvol=@snapshots/7/snapshot systemd.volatile=overlay rw\n",
        );
        let result = check_boot(&system).expect("check-boot runs");
        assert_eq!(result.failures, [FROM_SNAPSHOT]);
        assert!(system.exists(Path::new(status::FAILED_FILE)));
    }

    const ENCRYPTED_CMDLINE: &str = "root=/dev/mapper/system rootflags=subvol=@ rw quiet";
    const SYSTEM: &str = "/dev/disk/by-uuid/1111";
    const HOME: &str = "/dev/disk/by-uuid/2222";

    fn dump(device: &str) -> String {
        format!("cryptsetup luksDump --dump-json-metadata {device}")
    }

    /// An installed encrypted InayOS: the machine above, with the normal unified kernel
    /// image on the EFI system partition, both volumes in crypttab.initramfs, and each
    /// volume bound to PCR 7.
    fn encrypted() -> FakeSystem {
        let system = machine();
        system.file(
            encryption::CRYPTTAB,
            b"system UUID=1111 none tpm2-device=auto,discard\nhome UUID=2222 none tpm2-device=auto,discard\n",
        );
        system.file(
            uki::KERNEL_CMDLINE,
            format!("{ENCRYPTED_CMDLINE}\n").as_bytes(),
        );
        system.file(
            "/efi/EFI/inayos/normal.efi",
            &uki::tests::image(&[
                (".cmdline", ENCRYPTED_CMDLINE.as_bytes()),
                (".linux", &kernel_image(VERSION)),
                (".initrd", b"cpio"),
            ]),
        );
        system.respond(
            "lsinitcpio /run/inayos-boot-guard/initrd.img",
            ok(&listing(true)),
        );
        let build = format!(
            "ukify build --linux=/.snapshots/7/snapshot/boot/vmlinuz-linux --initrd=/.snapshots/7/snapshot/boot/initramfs-linux.img --cmdline=root=/dev/mapper/system rootflags=subvol=@snapshots/7/snapshot systemd.volatile=overlay rw quiet --output={PREVIOUS_NEW}"
        );
        system.respond(&build, ok(""));
        system.creates(&build, PREVIOUS_NEW);
        for device in [SYSTEM, HOME] {
            system.respond(
                &dump(device),
                ok(&encryption::tests::header(&[(1, 1, "7")])),
            );
        }
        system
    }

    const PREVIOUS_NEW: &str = "/efi/EFI/inayos/previous.efi.new";

    #[test]
    fn an_encrypted_update_builds_the_previous_image_and_keeps_the_normal_image() {
        let system = encrypted();
        let report = checked(&system);
        assert_eq!(report.failures, Vec::<String>::new());
        assert_eq!(report.notes, Vec::<String>::new());
        assert_eq!(report.previous, Some(7));
        assert!(system.exists(Path::new("/efi/EFI/inayos/previous.efi")));
        assert!(!system.exists(Path::new(PREVIOUS_NEW)));
        assert_eq!(entries(&system), ["inayos+2.conf", "inayos-previous.conf"]);
        assert!(entry(&system, "inayos+2.conf").contains("efi /EFI/inayos/normal.efi\n"));
        assert!(entry(&system, "inayos-previous.conf").contains("efi /EFI/inayos/previous.efi\n"));

        // The image keeps its path when it changes, and still gets new tries.
        renamed(&system, "inayos+2.conf", "inayos.conf");
        checked(&system);
        assert_eq!(entries(&system)[0], "inayos.conf");
        system.file(
            "/efi/EFI/inayos/normal.efi",
            &uki::tests::image(&[
                (".cmdline", ENCRYPTED_CMDLINE.as_bytes()),
                (".linux", &kernel_image(VERSION)),
                (".initrd", b"new cpio"),
            ]),
        );
        checked(&system);
        assert_eq!(entries(&system)[0], "inayos+2.conf");
    }

    #[test]
    fn with_secure_boot_on_the_encrypted_update_signs_the_previous_image() {
        let system = encrypted();
        system.file(checks::SECURE_BOOT_VARIABLE, &[6, 0, 0, 0, 1]);
        for file in [LOADER, "/efi/EFI/inayos/normal.efi", PREVIOUS_NEW] {
            signed(&system, file, 1);
        }
        system.respond(&format!("sbctl sign {PREVIOUS_NEW}"), ok(""));
        let report = checked(&system);
        assert_eq!(report.failures, Vec::<String>::new());
        assert_eq!(report.previous, Some(7));
        assert!(system.ran(&format!("sbctl sign {PREVIOUS_NEW}")));
        // The snapshot's own kernel is not checked: the signed image starts.
        assert!(!system.ran(
            "sbctl verify --json --disable-landlock /.snapshots/7/snapshot/boot/vmlinuz-linux"
        ));
        assert!(!system.ran("sbctl verify --json --disable-landlock /boot/vmlinuz-linux"));
    }

    #[test]
    fn an_encrypted_root_that_crypttab_does_not_open_fails_the_update() {
        let system = encrypted();
        system.file(uki::KERNEL_CMDLINE, b"root=/dev/mapper/root rw\n");
        system.file("/proc/cmdline", format!("{ENCRYPTED_CMDLINE}\n").as_bytes());
        let report = checked(&system);
        assert_eq!(
            report.failures,
            [
                "/etc/kernel/cmdline boots root=/dev/mapper/root, which is not a volume that /etc/crypttab.initramfs opens"
            ]
        );
        // The snapshot's image takes the options this system started with.
        assert!(report.starts_previous);
    }

    #[test]
    fn a_previous_image_that_cannot_be_built_leaves_no_entry() {
        let system = encrypted();
        system.respond(
            &format!(
                "ukify build --linux=/.snapshots/7/snapshot/boot/vmlinuz-linux --initrd=/.snapshots/7/snapshot/boot/initramfs-linux.img --cmdline=root=/dev/mapper/system rootflags=subvol=@snapshots/7/snapshot systemd.volatile=overlay rw quiet --output={PREVIOUS_NEW}"
            ),
            exit(1),
        );
        let report = checked(&system);
        assert_eq!(report.previous, None);
        assert!(report.notes[0].starts_with(
            "snapshot 7 cannot start, so it is not the previous system: ukify could not build it"
        ));
        assert_eq!(entries(&system), ["inayos.conf"]);
    }

    fn first_boot(system: &FakeSystem) {
        system.file("/proc/cmdline", format!("{ENCRYPTED_CMDLINE}\n").as_bytes());
        for device in [SYSTEM, HOME] {
            system.respond_in_turn(
                &dump(device),
                vec![
                    ok(&encryption::tests::header(&[(1, 1, "")])),
                    ok(&encryption::tests::header(&[(1, 1, ""), (2, 2, "7")])),
                    ok(&encryption::tests::header(&[(2, 2, "7")])),
                ],
            );
            for command in [
                format!(
                    "systemd-cryptenroll --unlock-tpm2-device=auto --tpm2-device=auto --tpm2-pcrs=7 {device}"
                ),
                format!("cryptsetup open --test-passphrase --token-only --token-id 2 {device}"),
                format!("systemd-cryptenroll --wipe-slot=1 {device}"),
            ] {
                system.respond(&command, ok(""));
            }
        }
    }

    #[test]
    fn the_first_encrypted_boot_binds_both_volumes_to_pcr7_and_records_it() {
        let system = encrypted();
        first_boot(&system);
        let result = check_boot(&system).expect("check-boot runs");
        assert!(result.passed, "{:?}", result.failures);
        assert_eq!(
            result.changes,
            [
                "system: enrolled TPM2 slot 2 bound to PCR 7",
                "system: wiped the replaced TPM2 slots 1",
                "home: enrolled TPM2 slot 2 bound to PCR 7",
                "home: wiped the replaced TPM2 slots 1",
            ]
        );
        assert_eq!(
            result.tpm,
            [
                "system: TPM2 slot 2 bound to PCR 7",
                "home: TPM2 slot 2 bound to PCR 7"
            ]
        );
        let status = status(&system).expect("readable").expect("recorded");
        assert_eq!(status.boot, Some(result));
    }

    #[test]
    fn with_sbctl_keys_and_secure_boot_off_the_temporary_slot_stays() {
        let system = encrypted();
        first_boot(&system);
        system.respond(
            "sbctl status --json",
            ok("{\"installed\":true,\"setup_mode\":true,\"secure_boot\":false}"),
        );
        system.file(checks::MACHINE_KEY, b"key");
        for device in [SYSTEM, HOME] {
            opens(&system, device, 1, true);
        }
        let result = check_boot(&system).expect("check-boot runs");
        assert!(!result.passed);
        assert_eq!(result.failures.len(), 2);
        assert!(
            result.failures[0]
                .contains("Secure Boot is off although sbctl holds the machine's keys")
        );
        assert!(
            !system
                .log
                .borrow()
                .iter()
                .any(|line| line.starts_with("systemd-cryptenroll"))
        );
    }

    #[test]
    fn a_boot_from_a_snapshot_leaves_the_tpm_slots_alone() {
        let system = encrypted();
        first_boot(&system);
        system.file(
            "/proc/cmdline",
            b"root=/dev/mapper/system rootflags=subvol=@snapshots/7/snapshot systemd.volatile=overlay rw\n",
        );
        let result = check_boot(&system).expect("check-boot runs");
        assert!(result.tpm.is_empty());
        assert!(system.log.borrow().is_empty());
    }

    #[test]
    fn prepare_firmware_update_does_nothing_on_a_plain_system() {
        let system = machine();
        assert_eq!(prepare_firmware_update(&system).expect("runs"), None);
        assert!(status(&system).expect("readable").is_none());
    }

    #[test]
    fn prepare_firmware_update_adds_and_records_a_temporary_slot_on_each_volume() {
        let system = encrypted();
        for device in [SYSTEM, HOME] {
            system.respond_in_turn(
                &dump(device),
                vec![
                    ok(&encryption::tests::header(&[(1, 1, "7")])),
                    ok(&encryption::tests::header(&[(1, 1, "7"), (2, 2, "")])),
                ],
            );
            system.respond(
                &format!("systemd-cryptenroll --unlock-tpm2-device=auto --tpm2-device=auto --tpm2-pcrs= {device}"),
                ok(""),
            );
        }
        let result = prepare_firmware_update(&system)
            .expect("runs")
            .expect("encrypted");
        assert!(result.passed);
        assert_eq!(result.changes.len(), 2);
        let status = status(&system).expect("readable").expect("recorded");
        assert_eq!(status.firmware, Some(result));
    }

    const BOOT_ID_FILE: &str = "/proc/sys/kernel/random/boot_id";

    fn opens(system: &FakeSystem, device: &str, token: u32, works: bool) {
        system.respond(
            &format!("cryptsetup open --test-passphrase --token-only --token-id {token} {device}"),
            if works { ok("") } else { exit(1) },
        );
    }

    #[test]
    fn a_boot_after_the_tpm_was_cleared_fails_and_names_rebind() {
        let system = encrypted();
        system.file("/proc/cmdline", format!("{ENCRYPTED_CMDLINE}\n").as_bytes());
        for device in [SYSTEM, HOME] {
            opens(&system, device, 1, false);
        }
        let result = check_boot(&system).expect("check-boot runs");
        assert!(!result.passed);
        assert_eq!(result.failures.len(), 2);
        assert!(
            result
                .failures
                .iter()
                .all(|f| f.contains("sudo inayos-recovery-key"))
        );
        assert_eq!(
            result.tpm[0],
            "system: TPM2 slot 1 bound to PCR 7, does not open the volume"
        );
        // The desktop notification watches this file.
        assert!(system.exists(Path::new(status::FAILED_FILE)));
    }

    #[test]
    fn rebind_asks_once_binds_both_volumes_and_records_a_passing_boot() {
        let system = encrypted();
        system.file("/proc/cmdline", format!("{ENCRYPTED_CMDLINE}\n").as_bytes());
        *system.secret.borrow_mut() = Some("aaaa-bbbb\n".to_owned());
        for device in [SYSTEM, HOME] {
            system.respond_in_turn(
                &dump(device),
                vec![
                    ok(&encryption::tests::header(&[(1, 1, "7")])),
                    ok(&encryption::tests::header(&[(2, 2, "7")])),
                ],
            );
            opens(&system, device, 1, false);
            opens(&system, device, 2, true);
            system.respond(
                &format!("systemd-cryptenroll --unlock-key-file=/run/inayos-boot-guard/recovery-key --tpm2-device=auto --tpm2-pcrs=7 --wipe-slot=1 {device}"),
                ok(""),
            );
        }
        let outcome = rebind(&system).expect("rebind runs");
        let RebindOutcome::Rebound(result) = outcome else {
            panic!("not rebound: {outcome:?}");
        };
        assert!(result.passed, "{:?}", result.failures);
        assert_eq!(result.changes.len(), 4);
        assert_eq!(
            result.tpm,
            [
                "system: TPM2 slot 2 bound to PCR 7",
                "home: TPM2 slot 2 bound to PCR 7"
            ]
        );
        let asked = system
            .log
            .borrow()
            .iter()
            .filter(|line| line.starts_with("ask "))
            .count();
        assert_eq!(asked, 1);
        assert!(!system.exists(Path::new(KEY_FILE)));
        assert!(!system.exists(Path::new(status::FAILED_FILE)));
    }

    #[test]
    fn rebind_with_secure_boot_off_asks_nothing() {
        let system = encrypted();
        system.respond(
            "sbctl status --json",
            ok("{\"installed\":true,\"setup_mode\":false,\"secure_boot\":false}"),
        );
        system.file(checks::MACHINE_KEY, b"key");
        let outcome = rebind(&system).expect("rebind runs");
        assert!(matches!(outcome, RebindOutcome::Refused(_)), "{outcome:?}");
        assert!(
            !system
                .log
                .borrow()
                .iter()
                .any(|line| line.starts_with("ask "))
        );
    }

    #[test]
    fn check_boot_keeps_the_temporary_slots_of_a_firmware_update_prepared_this_boot() {
        let system = encrypted();
        system.file("/proc/cmdline", format!("{ENCRYPTED_CMDLINE}\n").as_bytes());
        system.file(BOOT_ID_FILE, b"boot-a\n");
        for device in [SYSTEM, HOME] {
            system.respond_in_turn(
                &dump(device),
                vec![
                    ok(&encryption::tests::header(&[(1, 1, "7")])),
                    ok(&encryption::tests::header(&[(1, 1, "7"), (2, 2, "")])),
                ],
            );
            system.respond(
                &format!("systemd-cryptenroll --unlock-tpm2-device=auto --tpm2-device=auto --tpm2-pcrs= {device}"),
                ok(""),
            );
            opens(&system, device, 1, true);
            opens(&system, device, 2, true);
        }
        let prepared = prepare_firmware_update(&system)
            .expect("runs")
            .expect("encrypted");
        assert_eq!(prepared.boot_id.as_deref(), Some("boot-a"));

        // The boot service runs after the preparation, during the same boot.
        let result = check_boot(&system).expect("check-boot runs");
        assert!(result.passed, "{:?}", result.failures);
        assert!(result.changes.is_empty());
        assert_eq!(result.notes.len(), 2);
        assert!(
            !system
                .log
                .borrow()
                .iter()
                .any(|line| line.contains("--tpm2-pcrs=7"))
        );
        let recorded = status(&system).expect("readable").expect("recorded");
        assert!(recorded.firmware.is_some());

        // At the next boot the preparation is over, so its result goes.
        system.file(BOOT_ID_FILE, b"boot-b\n");
        for device in [SYSTEM, HOME] {
            system.respond_in_turn(
                &dump(device),
                vec![
                    ok(&encryption::tests::header(&[(1, 1, "7"), (2, 2, "")])),
                    ok(&encryption::tests::header(&[
                        (1, 1, "7"),
                        (2, 2, ""),
                        (3, 3, "7"),
                    ])),
                    ok(&encryption::tests::header(&[(3, 3, "7")])),
                ],
            );
            system.respond(
                &format!("systemd-cryptenroll --unlock-tpm2-device=auto --tpm2-device=auto --tpm2-pcrs=7 {device}"),
                ok(""),
            );
            opens(&system, device, 3, true);
            system.respond(
                &format!("systemd-cryptenroll --wipe-slot=1,2 {device}"),
                ok(""),
            );
        }
        let result = check_boot(&system).expect("check-boot runs");
        assert!(result.passed, "{:?}", result.failures);
        let recorded = status(&system).expect("readable").expect("recorded");
        assert!(recorded.firmware.is_none());
    }
}
