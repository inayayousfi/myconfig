//! The steps of the boot chain scenarios: the checks of Secure Boot and of the guard on an
//! installed system, the pacman transactions that leave a system that cannot start, and the
//! start of the previous system that follows them with no key pressed.

use std::thread;
use std::time::Duration;

use super::boot_checks::{self, Entries, GuardStatus};
use super::{Scenario, StepError, sudo};
use crate::ssh::Guest;

/// The programs of the boot guard, which work on the same record.
const GUARD_PROGRAMS: [&str; 4] = [
    "inayos-boot-guard",
    "inayos-wait-for-screen",
    "inayos-before-firmware-update",
    "inayos-recovery-key",
];
const SECURE_BOOT_VARIABLE: &str =
    "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
pub(super) const GUARD: &str = "/usr/bin/inayos-boot-guard";
const GUARD_STATUS: &str = "/var/lib/inayos-boot-guard/status.json";
const GUARD_FAILED: &str = "/var/lib/inayos-boot-guard/failed";
/// Prints each entry of the guard after a line with its file name.
const ENTRIES_SCRIPT: &str = "sh -c 'cd /efi/loader/entries && for file in inayos*.conf; do echo \"== $file\"; cat \"$file\"; done'";
const BREAK_SCRIPT: &str = include_str!("../../scenario/break-boot.sh");
const ANTI_CHEAT_SCRIPT: &str = include_str!("../../scenario/check-anti-cheat.sh");
const BREAK_DROP_IN: &str = "/etc/mkinitcpio.conf.d/zz-test-break.conf";
const BREAK_START_SCRIPT: &str = include_str!("../../scenario/break-start.sh");
const GUARD_BOOT_UNIT: &str = "inayos-boot-guard.service";
const GUARD_BOOT_WAITS: u32 = 30;
/// What the guard says in a system started from a snapshot.
const FROM_SNAPSHOT: &str = "this is InayOS from before the last update";
const GUARD_BOOT_WAIT: Duration = Duration::from_secs(2);

impl Scenario {
    /// Checks that the firmware runs with Secure Boot on and that `sbctl verify` finds no
    /// unsigned file.
    pub(super) fn check_secure_boot(&mut self, user: &Guest) -> Result<(), StepError> {
        println!("vm: checking that Secure Boot is on");
        let od = user.run(&format!("od -An -tu1 {SECURE_BOOT_VARIABLE}"))?;
        if boot_checks::efivar_on(&od) != Some(true) {
            return Err(StepError::Check(format!(
                "the SecureBoot firmware variable is not 1: {:?}",
                od.trim()
            )));
        }
        println!("vm: checking the signatures with sbctl verify");
        // sbctl's exit status does not count: the file list below decides, and an empty list fails.
        let output = user.run(&format!("{} || true", sudo("sbctl verify 2>&1")))?;
        self.write("sbctl-verify.txt", &output)?;
        let mut verified = boot_checks::verified(&output);
        if verified.signed.is_empty() && verified.unsigned.is_empty() {
            return Err(StepError::Check(format!(
                "sbctl verify lists no file:\n{output}"
            )));
        }
        // sbctl knows only the machine's keys, and with the signed kernel no file needs them.
        // The guard and eac-status check CachyOS's.
        verified
            .unsigned
            .retain(|file| !file.contains("cachyos-eac"));
        if !verified.unsigned.is_empty() {
            return Err(StepError::Check(format!(
                "sbctl verify lists unsigned files: {}",
                verified.unsigned.join(", ")
            )));
        }
        println!(
            "vm: Secure Boot is on, and sbctl verify lists {} signed files",
            verified.signed.len()
        );
        Ok(())
    }

    /// Checks that CachyOS's own tool finds nothing that Easy Anti-Cheat would refuse.
    pub(super) fn check_anti_cheat(&mut self, user: &Guest) -> Result<(), StepError> {
        println!("vm: checking the start with CachyOS's eac-status");
        let script = self.write("check-anti-cheat.sh", ANTI_CHEAT_SCRIPT)?;
        user.copy_to(&script, "/tmp/check-anti-cheat.sh")?;
        user.run_logged(
            &sudo("bash /tmp/check-anti-cheat.sh"),
            &self.log("check-anti-cheat"),
        )?;
        let output = user.run("cat /tmp/eac-status.txt")?;
        self.write("eac-status.txt", &output)?;
        let refused = boot_checks::anti_cheat_failures(&output).map_err(StepError::Check)?;
        if refused.is_empty() {
            return Ok(());
        }
        Err(StepError::Check(format!(
            "eac-status refuses this start: {}",
            refused.join("; ")
        )))
    }

    /// Checks the guard on a new installed system: its last result passed, the current system
    /// starts by default, and the previous system's entry starts a pre snapshot that snapper
    /// lists with a kernel that is on the EFI system partition.
    pub(super) fn check_guard_after_install(&mut self, user: &Guest) -> Result<(), StepError> {
        println!("vm: checking the guard's result and its boot entries");
        let status = self.guard_status(user, "install")?;
        if !status.passed {
            return Err(StepError::Check(format!(
                "the guard's last result failed: {}",
                status.failures.join("; ")
            )));
        }
        let entries = self.entries(user, "install")?;
        let snapshots = self.snapshots(user)?;
        let snapshot =
            boot_checks::previous_entry_snapshot(&entries, &snapshots).map_err(StepError::Check)?;
        let kernel = entries
            .previous()
            .and_then(|entry| entry.kernel.as_deref())
            .unwrap_or_default();
        if user.run(&sudo(&format!("test -f /efi{kernel}"))).is_err() {
            return Err(StepError::Check(format!(
                "the previous system's kernel /efi{kernel} does not exist"
            )));
        }
        if entries.current_is_out() {
            return Err(StepError::Check(
                "the guard passed, but the current system has no tries left".to_owned(),
            ));
        }
        println!("vm: the guard passed, and the previous system is snapshot {snapshot}");
        Ok(())
    }

    /// Puts the guard built from the working tree in place of the installed one, and checks
    /// that it passes on the system before the broken transaction.
    pub(super) fn put_fresh_guard(&mut self, user: &Guest) -> Result<(), StepError> {
        println!("vm: putting the guard built from the working tree in place");
        for name in GUARD_PROGRAMS {
            let program = self
                .binaries
                .iter()
                .find(|binary| binary.executable == name)
                .expect("the scenarios build the guard's programs");
            let copy = format!("/tmp/{name}");
            user.copy_to(&program.local, &copy)?;
            user.run(&sudo(&format!("install -m 755 {copy} /usr/bin/{name}")))?;
        }
        user.run_logged(
            &sudo(&format!("{GUARD} check-update")),
            &self.log("guard-before"),
        )?;
        let status = self.guard_status(user, "before")?;
        if !status.passed {
            return Err(StepError::Check(format!(
                "the guard fails before the boot files are broken: {}",
                status.failures.join("; ")
            )));
        }
        Ok(())
    }

    /// Runs the pacman transaction that rebuilds the boot files without kernel modules, and
    /// returns the number of the pre snapshot that snap-pac took of it.
    pub(super) fn break_boot_files(&mut self, user: &Guest) -> Result<u32, StepError> {
        println!("vm: reinstalling linux with an initramfs that leaves the kernel modules out");
        self.break_with(user, "break-boot", BREAK_SCRIPT)
    }

    /// Changes the initramfs in a pacman transaction that the guard finds sound, then takes
    /// away the program that the kernel starts after it. Returns the number of the pre
    /// snapshot, which still has that program.
    pub(super) fn break_start(&mut self, user: &Guest) -> Result<u32, StepError> {
        println!("vm: changing the initramfs, then breaking the systemd it hands over to");
        self.break_with(user, "break-start", BREAK_START_SCRIPT)
    }

    /// Runs `script`, which makes a transaction of the linux package, and returns the number
    /// of its pre snapshot.
    fn break_with(&mut self, user: &Guest, name: &str, script: &str) -> Result<u32, StepError> {
        let before = self
            .snapshots(user)?
            .iter()
            .map(|snapshot| snapshot.number)
            .max()
            .unwrap_or_default();
        let script = self.write(&format!("{name}.sh"), script)?;
        user.copy_to(&script, "/tmp/break.sh")?;
        user.run_logged(
            &sudo(&format!("bash /tmp/break.sh {BREAK_DROP_IN}")),
            &self.log(name),
        )?;
        let snapshots = self.snapshots(user)?;
        let Some(pre) = boot_checks::newest_pre_after(&snapshots, before) else {
            return Err(StepError::Check(format!(
                "snap-pac took no pre snapshot of the transaction: snapper lists none after {before}"
            )));
        };
        if !pre.description.contains("linux") {
            return Err(StepError::Check(format!(
                "the pre snapshot {} describes {:?}, not the linux transaction",
                pre.number, pre.description
            )));
        }
        println!("vm: snap-pac took the pre snapshot {}", pre.number);
        Ok(pre.number)
    }

    /// Checks that the guard caught the broken boot files: its result failed, its failed file
    /// exists for the notification, and the previous system is `snapshot` and starts next.
    pub(super) fn check_guard_caught(
        &mut self,
        user: &Guest,
        snapshot: u32,
    ) -> Result<(), StepError> {
        println!("vm: checking that the guard caught the broken boot files");
        let status = self.guard_status(user, "broken")?;
        if status.passed || status.failures.is_empty() {
            return Err(StepError::Check(format!(
                "the guard did not report the initramfs without modules: {status:?}"
            )));
        }
        if user.run(&sudo(&format!("test -e {GUARD_FAILED}"))).is_err() {
            return Err(StepError::Check(format!(
                "the guard failed but left no {GUARD_FAILED} for the notification"
            )));
        }
        let entries = self.entries(user, "broken")?;
        if let Some(problem) = boot_checks::previous_entry_problem(&entries, snapshot) {
            return Err(StepError::Check(problem));
        }
        if !entries.current_is_out() {
            return Err(StepError::Check(
                "the guard failed, but the current system still has tries".to_owned(),
            ));
        }
        println!(
            "vm: the guard reported {}, and the previous system starts next",
            status.failures.join("; ")
        );
        Ok(())
    }

    /// Checks that the guard passed a system that will not start, so only its failed starts
    /// can bring the previous system, `snapshot`, back.
    pub(super) fn check_guard_passed(
        &mut self,
        user: &Guest,
        snapshot: u32,
    ) -> Result<(), StepError> {
        let status = self.guard_status(user, "unseen")?;
        let entries = self.entries(user, "unseen")?;
        if !status.passed || entries.current_is_out() {
            return Err(StepError::Check(format!(
                "the guard already caught what only a start should show: {}",
                status.failures.join("; ")
            )));
        }
        match boot_checks::previous_entry_problem(&entries, snapshot) {
            Some(problem) => Err(StepError::Check(problem)),
            None => Ok(()),
        }
    }

    /// Checks that the machine runs `snapshot` on systemd's overlay, with `/home` and
    /// `/var/log` mounted and the guard's boot check run and passed.
    pub(super) fn check_booted_snapshot(
        &mut self,
        user: &Guest,
        snapshot: u32,
    ) -> Result<(), StepError> {
        println!("vm: checking that the machine booted snapshot {snapshot}");
        let cmdline = user.run("cat /proc/cmdline")?;
        if boot_checks::booted_snapshot(&cmdline) != Some(snapshot)
            || !boot_checks::volatile_overlay(&cmdline)
        {
            return Err(StepError::Check(format!(
                "the kernel command line does not boot snapshot {snapshot} on the overlay: {}",
                cmdline.trim()
            )));
        }
        let mounts = user.run(
            "findmnt -no FSTYPE / && findmnt -no FSTYPE /home && findmnt -no FSTYPE /var/log",
        )?;
        if mounts != "overlay\next4\nbtrfs\n" {
            return Err(StepError::Check(format!(
                "/, /home and /var/log are {mounts:?}, not overlay, ext4 and Btrfs"
            )));
        }
        self.check_snapshot_reported(user)?;
        println!(
            "vm: the machine runs snapshot {snapshot} on the overlay, with /home and /var/log mounted"
        );
        Ok(())
    }

    /// Waits until the guard's status says that the previous system runs, which the desktop
    /// shows to the person.
    fn check_snapshot_reported(&self, user: &Guest) -> Result<(), StepError> {
        for _ in 0..GUARD_BOOT_WAITS {
            let status = self.guard_status(user, "snapshot")?;
            if status
                .failures
                .iter()
                .any(|failure| failure.contains(FROM_SNAPSHOT))
            {
                return Ok(());
            }
            thread::sleep(GUARD_BOOT_WAIT);
        }
        Err(StepError::Check(format!(
            "the guard's status does not say {FROM_SNAPSHOT:?} on the snapshot"
        )))
    }

    /// Waits until inayos-boot-guard.service has run in this boot, and checks that it exited
    /// with status 0.
    pub(super) fn check_guard_boot_ran(&self, user: &Guest) -> Result<(), StepError> {
        let command = format!(
            "systemctl show -p LoadState,ActiveState,Result,ExecMainStartTimestampMonotonic,ExecMainStatus {GUARD_BOOT_UNIT}"
        );
        for _ in 0..GUARD_BOOT_WAITS {
            match boot_checks::unit_run(&user.run(&command)?) {
                boot_checks::UnitRun::Succeeded => return Ok(()),
                boot_checks::UnitRun::Running => thread::sleep(GUARD_BOOT_WAIT),
                boot_checks::UnitRun::Problem(problem) => {
                    return Err(StepError::Check(format!(
                        "{GUARD_BOOT_UNIT} on the snapshot: {problem}"
                    )));
                }
            }
        }
        Err(StepError::Check(format!(
            "{GUARD_BOOT_UNIT} still runs after {} seconds",
            GUARD_BOOT_WAITS as u64 * GUARD_BOOT_WAIT.as_secs()
        )))
    }

    /// Reads the guard's status file and keeps a copy named after `label` in the layer.
    fn guard_status(&self, user: &Guest, label: &str) -> Result<GuardStatus, StepError> {
        let json = user.run(&sudo(&format!("cat {GUARD_STATUS}")))?;
        self.write(&format!("guard-status-{label}.json"), &json)?;
        boot_checks::guard_status(&json).map_err(StepError::Check)
    }

    /// Reads the guard's boot entries, and keeps a copy named after `label` in the layer.
    fn entries(&self, user: &Guest, label: &str) -> Result<Entries, StepError> {
        let text = user.run(&sudo(ENTRIES_SCRIPT))?;
        self.write(&format!("boot-entries-{label}.txt"), &text)?;
        Ok(Entries::parse(&text))
    }

    fn snapshots(&self, user: &Guest) -> Result<Vec<boot_checks::Snapshot>, StepError> {
        let json = user.run(&sudo("snapper --no-dbus --jsonout -c root list"))?;
        boot_checks::snapshots(&json).map_err(StepError::Check)
    }
}
