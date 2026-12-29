//! Runs `inayos-setup install` and `inayos-setup verify` as the user inside the new system, in installer
//! mode: first for the vital modules, whose failure stops the install, then for the comfort
//! modules, whose failure leaves a working system that names them. With Secure Boot, it
//! enrolls the keys of the new system between the installs and the verifies, once the vital
//! install has passed.
use std::path::Path;

use super::{Machine, TARGET, checks::ModulePlan, user::NewUser};
use crate::{Answers, Error, host::Command, inventory, modules::SECURE_BOOT_MODULE};

/// Where the `inayos` package puts the InayOS binary in the new system.
pub(crate) const SYSTEM_BINARY: &str = "/usr/bin/inayos-setup";
/// Where the `inayos` package puts the boot guard in the new system.
pub(crate) const GUARD_BINARY: &str = "/usr/bin/inayos-boot-guard";
/// Where the questions' answers wait for `inayos-setup install`, inside the new system.
/// `arch-chroot -S` mounts an empty `/tmp`, so the file lives in `/var/tmp`.
pub(crate) const QUESTIONS: &str = "/var/tmp/inayos-answers.json";

/// Runs the modules of `plan`. Returns whether every comfort module installed and verified;
/// a vital failure is an error.
pub(crate) fn run(
    m: &Machine,
    answers: &Answers,
    user: &NewUser,
    plan: &ModulePlan,
) -> Result<bool, Error> {
    let questions = in_target(QUESTIONS);
    let json = serde_json::to_string_pretty(&answers.questions)
        .expect("a map of strings to booleans always serializes");
    m.write(&questions, &json, 0o600)?;
    m.chown(&questions, user.uid, user.gid)?;

    let install = |modules: &[String]| {
        as_user(&user.name)
            .args(["install", "--installer-mode", "--answers", QUESTIONS])
            .args(modules.iter().cloned())
    };
    let verify = |modules: &[String]| {
        as_user(&user.name)
            .args(["verify", "--installer-mode"])
            .args(modules.iter().cloned())
    };

    // `inayos-setup install` without names installs the whole profile, so an empty list runs
    // nothing.
    if !plan.vital.is_empty() {
        m.sink.step("Installing the vital InayOS modules");
        m.run(install(&plan.vital))?;
    }
    let mut comfort_passed = plan.comfort.is_empty()
        || comfort(
            m,
            "Installing the other InayOS modules",
            install(&plan.comfort),
        )?;

    if plan.vital.iter().any(|name| name == SECURE_BOOT_MODULE) {
        enroll_keys(m)?;
        // The guard built its images while Secure Boot was still off, so they are unsigned
        // until it checks again with the keys enrolled.
        m.sink.step("Checking the boot files with the guard");
        m.run(Command::action("arch-chroot").args([TARGET, GUARD_BINARY, "check-update"]))?;
    }

    if !plan.vital.is_empty() {
        m.sink.step("Verifying the vital InayOS modules");
        m.run(verify(&plan.vital))?;
    }
    if comfort_passed && !plan.comfort.is_empty() {
        comfort_passed = comfort(
            m,
            "Verifying the other InayOS modules",
            verify(&plan.comfort),
        )?;
    }
    Ok(comfort_passed)
}

/// Runs `command` for comfort modules and returns whether it passed. Its failure is no error:
/// the module runner has named the failed modules in the output.
fn comfort(m: &Machine, step: &str, command: Command) -> Result<bool, Error> {
    m.sink.step(step);
    let passed = m.run_any(&command)?.success();
    if !passed {
        m.sink.step(COMFORT_FAILED);
    }
    Ok(passed)
}

/// What the install says when comfort modules failed.
pub(crate) const COMFORT_FAILED: &str = "Some optional InayOS modules failed. The system works without them: \
     after the first login, run `inayos-setup install` to try them again";

/// The firmware's built-in signature database.
const FIRMWARE_DEFAULT_DB: &str =
    "/sys/firmware/efi/efivars/dbDefault-8be4df61-93ca-11d2-aa0d-00e098032b8c";

/// The certificates of others that sbctl enrolls beside its own keys, in the new system.
const CUSTOM_KEYS: &str = "/var/lib/sbctl/keys/custom/db";

/// Enrolls the keys that the secure-boot module created and signed every boot file with.
/// It comes after the whole install passed, because from then on the firmware refuses the
/// unsigned installer stick, so a failed install could not be retried from it.
fn enroll_keys(m: &Machine) -> Result<(), Error> {
    m.sink
        .step("Enrolling the Secure Boot keys into the firmware");
    let mut enroll =
        Command::action("arch-chroot").args([TARGET, "sbctl", "enroll-keys", "--microsoft"]);
    // Some firmware, OVMF among them, has no built-in signature database, and the flag then
    // fails.
    if m.host.exists(Path::new(FIRMWARE_DEFAULT_DB)) {
        enroll = enroll.args(["--firmware-builtin"]);
    }
    // The kernel module puts CachyOS's certificate there, which the signed kernel needs.
    if m.exists(&in_target(CUSTOM_KEYS)) {
        enroll = enroll.arg("--custom");
    }
    m.run(enroll)?;
    if inventory::secure_boot_setup_mode(m.host)? {
        return Err(Error::KeysNotEnrolled);
    }
    Ok(())
}

fn in_target(path: &str) -> std::path::PathBuf {
    Path::new(TARGET).join(path.trim_start_matches('/'))
}

/// `inayos` run as `user` in the new system: no login session, a cleared environment, and
/// systemd told it runs offline. `arch-chroot -S` mounts a small, empty `/tmp` that only root
/// can write, so temporary files go to `/var/tmp`. Programs that use `/tmp` whatever `TMPDIR`
/// says, such as `dbus-daemon` for its socket, need it open to everyone, as on any system.
fn as_user(user: &str) -> Command {
    Command::action("arch-chroot").args([
        "-S",
        "-u",
        user,
        TARGET,
        "sh",
        "-c",
        "sudo chmod 1777 /tmp && exec env \"$@\"",
        "sh",
        "SYSTEMD_OFFLINE=1",
        "TMPDIR=/var/tmp",
        SYSTEM_BINARY,
    ])
}
