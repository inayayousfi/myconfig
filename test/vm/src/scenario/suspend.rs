//! The steps of the sleep scenarios: suspend with `s2idle`, as the laptop does, or with
//! `deep`, hybrid sleep, and suspend then hibernate, each on the plain and the encrypted kept
//! disk. The guest offers both suspend modes, so systemd's `MemorySleepMode` picks one.

use std::thread;
use std::time::{Duration, Instant};

use super::encryption::Marker;
use super::{DESKTOP_TIMEOUT, Name, POLL, Scenario, StepError, run_succeeds, sudo, user_power_off};
use crate::os::GUEST_USER;
use crate::ssh::Guest;
use crate::vm::VmError;

/// How long the guest has to fall asleep. Hybrid sleep writes the memory image first.
const ASLEEP_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// How long the guest stays asleep before the key press.
const ASLEEP_TIME: Duration = Duration::from_secs(30);
/// How much of `ASLEEP_TIME` the kernel must report as spent asleep. The guest stops answering
/// SSH a moment before the kernel's own entry line.
const ASLEEP_MINIMUM: Duration = Duration::from_secs(20);
/// How long the guest has to answer SSH again after the first key press.
const WAKE_TIMEOUT: Duration = Duration::from_secs(2 * 60);
/// How long suspend then hibernate sleeps before it hibernates.
const HIBERNATE_DELAY: Duration = Duration::from_secs(60);
/// How long suspend then hibernate has to power the guest off.
const HIBERNATE_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// How long QEMU has to quit when the test cuts the power.
const QUIT_TIMEOUT: Duration = Duration::from_secs(60);
/// The configuration that the test adds to systemd-sleep.
const SLEEP_CONF: &str = "/etc/systemd/sleep.conf.d/inayos-test.conf";
/// The pids of the session's shell and compositor, one per line.
const SESSION_PIDS: &str = "pgrep -u {user} -x plasmashell; pgrep -u {user} -x kwin_wayland";
const USER_SERVICES: &str =
    "inayos-kanata-tray.service inayos-kanata.service inayos-handy.service docker.service";

/// How the kernel suspends to memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    /// The processor idles and the devices stay powered, the only mode of the laptop.
    S2idle,
    /// Only the memory stays powered: ACPI S3, which QEMU reports as `suspended`.
    Deep,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Mode::S2idle => "s2idle",
            Mode::Deep => "deep",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Suspend(Mode),
    /// Writes the memory image, then suspends with `deep`, so a power cut while asleep resumes
    /// from the image. `deep` lets QEMU report the moment the guest is asleep.
    Hybrid,
    /// Suspends with `deep`, and hibernates once it wakes after `HIBERNATE_DELAY`. systemd
    /// sets the clock alarm to wake the machine then, but in QEMU the alarm does not wake the
    /// guest, so the test presses Shift after the delay.
    ThenHibernate,
}

impl Kind {
    fn mode(self) -> Mode {
        match self {
            Kind::Suspend(mode) => mode,
            Kind::Hybrid | Kind::ThenHibernate => Mode::Deep,
        }
    }

    fn hibernates(self) -> bool {
        !matches!(self, Kind::Suspend(_))
    }
}

/// The sleep that `name` tests, and whether it starts from the encrypted disk.
pub(super) fn sleep_of(name: Name) -> Option<(Kind, bool)> {
    Some(match name {
        Name::Suspend => (Kind::Suspend(Mode::S2idle), false),
        Name::SuspendEncrypted => (Kind::Suspend(Mode::S2idle), true),
        Name::SuspendDeep => (Kind::Suspend(Mode::Deep), false),
        Name::SuspendDeepEncrypted => (Kind::Suspend(Mode::Deep), true),
        Name::HybridSleep => (Kind::Hybrid, false),
        Name::HybridSleepEncrypted => (Kind::Hybrid, true),
        Name::SuspendThenHibernate => (Kind::ThenHibernate, false),
        Name::SuspendThenHibernateEncrypted => (Kind::ThenHibernate, true),
        _ => return None,
    })
}

/// What runs before the guest sleeps, which must run with the same pids after it wakes.
pub(super) struct Awake {
    marker: Marker,
    session: String,
}

impl Scenario {
    /// Runs the sleep scenario of `kind` on the plain or the encrypted kept disk.
    pub(super) fn sleep_scenario(&mut self, kind: Kind, encrypted: bool) -> Result<(), StepError> {
        let user = self.boot_installed()?;
        let user = if encrypted {
            self.check_unlocked_without_prompt("first-boot")?;
            self.check_guard_boot_ran(&user)?;
            // As in hibernate-encrypted: the first boot after the install has another memory
            // map than later boots, and a resume refuses an image made under another one.
            self.save_memory_map(&user, "first-boot")?;
            self.power_off(&user, &user_power_off())?;
            let user = self.boot_installed()?;
            self.check_unlocked_without_prompt("second-boot")?;
            user
        } else {
            user
        };
        self.check_desktop(&user)?;
        self.configure_sleep(&user, kind)?;
        if kind.hibernates() {
            self.wait_for_swap_file(&user)?;
        }
        let awake = self.record_awake(&user)?;
        match kind {
            Kind::Suspend(mode) => {
                self.fall_asleep(&user, "suspend", mode)?;
                self.wake(&user, mode)?;
                self.check_same_boot(&user, &awake)?;
                self.check_slept(&user, mode)?;
                self.check_session(&user, &awake, "woke")
            }
            Kind::Hybrid => {
                self.fall_asleep(&user, "hybrid-sleep", Mode::Deep)?;
                self.wake(&user, Mode::Deep)?;
                self.check_same_boot(&user, &awake)?;
                self.check_session(&user, &awake, "woke")?;
                self.save_memory_map(&user, "hibernated")?;
                self.fall_asleep(&user, "hybrid-sleep", Mode::Deep)?;
                self.cut_power()?;
                let user = self.boot_resumed(encrypted)?;
                self.check_resumed(&user, &awake.marker)?;
                self.check_session(&user, &awake, "resumed")
            }
            Kind::ThenHibernate => {
                self.save_memory_map(&user, "hibernated")?;
                self.fall_asleep(&user, "suspend-then-hibernate", Mode::Deep)?;
                self.wake_after_delay()?;
                self.wait_for_hibernation()?;
                println!("vm: the guest hibernated once it woke after the delay");
                let user = self.boot_resumed(encrypted)?;
                self.check_resumed(&user, &awake.marker)?;
                self.check_session(&user, &awake, "resumed")
            }
        }
    }

    /// Makes systemd-sleep use the suspend mode of `kind`, and the delay of suspend then
    /// hibernate.
    fn configure_sleep(&mut self, user: &Guest, kind: Kind) -> Result<(), StepError> {
        let modes = user.run("cat /sys/power/mem_sleep")?;
        let mode = kind.mode().name();
        println!(
            "vm: the guest offers the sleep modes {}; the test uses {mode}",
            modes.trim()
        );
        if !modes
            .split_whitespace()
            .any(|offered| offered.trim_matches(['[', ']']) == mode)
        {
            return Err(StepError::Check(format!(
                "the guest does not offer the sleep mode {mode}: {}",
                modes.trim()
            )));
        }
        let delay = HIBERNATE_DELAY.as_secs();
        user.run(&sudo(&format!(
            "sh -c 'mkdir -p /etc/systemd/sleep.conf.d && printf \"[Sleep]\\nMemorySleepMode={mode}\\nHibernateDelaySec={delay}s\\n\" > {SLEEP_CONF}'"
        )))?;
        Ok(())
    }

    /// Starts the marker process and notes the pids of the session.
    fn record_awake(&mut self, user: &Guest) -> Result<Awake, StepError> {
        let marker = self.start_marker(user)?;
        let session = user.run(&SESSION_PIDS.replace("{user}", GUEST_USER))?;
        if session.lines().count() != 2 {
            return Err(StepError::Check(format!(
                "plasmashell and kwin_wayland do not each run once before sleeping: {session:?}"
            )));
        }
        Ok(Awake {
            marker,
            session: session.trim().to_owned(),
        })
    }

    /// Runs `systemctl <action>` and waits until the guest sleeps: with `deep`, until QEMU
    /// reports it suspended, and with `s2idle`, until it stops answering SSH.
    fn fall_asleep(&mut self, user: &Guest, action: &str, mode: Mode) -> Result<(), StepError> {
        println!("vm: running systemctl {action} with {}", mode.name());
        user.run(&sudo(&later(action)))?;
        let deadline = Instant::now() + ASLEEP_TIMEOUT;
        loop {
            self.vm().check_running()?;
            let asleep = match mode {
                Mode::Deep => self.qemu_status()? == "suspended",
                // A sleeping guest does not finish the SSH handshake, which ends the call with
                // an error after ConnectTimeout.
                Mode::S2idle => user.run("true").is_err(),
            };
            if asleep {
                break;
            }
            if Instant::now() >= deadline {
                return Err(StepError::Check(format!(
                    "the guest was not asleep {} s after systemctl {action}",
                    ASLEEP_TIMEOUT.as_secs()
                )));
            }
            thread::sleep(POLL);
        }
        println!("vm: the guest sleeps");
        self.screenshot(&format!("asleep-{action}.png"))?;
        Ok(())
    }

    /// The run state that QEMU reports, such as `running` or `suspended`.
    fn qemu_status(&mut self) -> Result<String, StepError> {
        let status = self
            .vm()
            .qmp()?
            .execute("query-status", serde_json::json!({}))?;
        Ok(status
            .get("status")
            .and_then(|status| status.as_str())
            .unwrap_or_default()
            .to_owned())
    }

    /// Stops QEMU while the guest sleeps, which the guest cannot tell from a power cut. QEMU's
    /// `quit` first writes out the disk changes that QEMU itself still holds, as a real disk
    /// writes its cache before the machine sleeps. Killing QEMU loses some of them, and the
    /// kernel then finds the memory image corrupt.
    fn cut_power(&mut self) -> Result<(), StepError> {
        println!("vm: cutting the power while the guest sleeps");
        // QEMU may close the connection before it answers.
        let _ = self.vm().qmp()?.execute("quit", serde_json::json!({}));
        let deadline = Instant::now() + QUIT_TIMEOUT;
        loop {
            match self.vm().check_running() {
                Ok(()) => {}
                Err(VmError::Exited { .. }) => break,
                Err(error) => return Err(error.into()),
            }
            if Instant::now() >= deadline {
                return Err(StepError::Check(format!(
                    "QEMU did not quit within {} s",
                    QUIT_TIMEOUT.as_secs()
                )));
            }
            thread::sleep(POLL);
        }
        self.vm = None;
        Ok(())
    }

    /// Presses Shift once the guest has slept longer than `HIBERNATE_DELAY`, until QEMU no
    /// longer reports it suspended. The guest may hibernate and QEMU stop at any moment, which
    /// ends the wait.
    fn wake_after_delay(&mut self) -> Result<(), StepError> {
        thread::sleep(HIBERNATE_DELAY + ASLEEP_TIME);
        println!("vm: pressing Shift after the delay");
        let deadline = Instant::now() + WAKE_TIMEOUT;
        loop {
            let pressed = self.qemu_status().and_then(|status| {
                if status == "suspended" {
                    self.vm().qmp()?.send_keys(&["shift"])?;
                }
                Ok(status == "suspended")
            });
            match pressed {
                Ok(true) => {}
                Ok(false) => break,
                Err(_) if matches!(self.vm().check_running(), Err(VmError::Exited { .. })) => {
                    break;
                }
                Err(error) => return Err(error),
            }
            if Instant::now() >= deadline {
                return Err(StepError::Check(format!(
                    "the guest still slept {} s after pressing Shift",
                    WAKE_TIMEOUT.as_secs()
                )));
            }
            thread::sleep(POLL);
        }
        Ok(())
    }

    /// Waits until the guest powers off as it hibernates.
    fn wait_for_hibernation(&mut self) -> Result<(), StepError> {
        let deadline = Instant::now() + HIBERNATE_TIMEOUT;
        loop {
            match self.vm().check_running() {
                Ok(()) => {}
                Err(VmError::Exited { .. }) => break,
                Err(error) => return Err(error.into()),
            }
            if Instant::now() >= deadline {
                self.screenshot("not-hibernated.png")?;
                return Err(StepError::Check(format!(
                    "the guest did not hibernate within {} s of waking after the delay",
                    HIBERNATE_TIMEOUT.as_secs()
                )));
            }
            thread::sleep(POLL);
        }
        self.vm = None;
        Ok(())
    }

    /// Lets the guest sleep for `ASLEEP_TIME`, then wakes it until it answers again: with
    /// `deep`, by pressing Shift, and with `s2idle`, by pressing the power button once, because a key
    /// does not wake an `s2idle` guest. A power button press that wakes
    /// the kernel reaches no program, so it does not power the guest off.
    fn wake(&mut self, user: &Guest, mode: Mode) -> Result<(), StepError> {
        thread::sleep(ASLEEP_TIME);
        if user.run("true").is_ok() {
            return Err(StepError::Check(
                "the guest woke up by itself before the key press".to_owned(),
            ));
        }
        let deadline = Instant::now() + WAKE_TIMEOUT;
        if mode == Mode::S2idle {
            println!("vm: pressing the power button to wake the guest");
            self.vm()
                .qmp()?
                .execute("system_powerdown", serde_json::json!({}))?;
        } else {
            println!("vm: pressing Shift to wake the guest");
        }
        loop {
            if mode == Mode::Deep {
                self.vm().qmp()?.send_keys(&["shift"])?;
            }
            if user.run("true").is_ok() {
                break;
            }
            if Instant::now() >= deadline {
                return Err(StepError::Check(format!(
                    "the guest did not answer within {} s of the wake-up press; QEMU reports it {}",
                    WAKE_TIMEOUT.as_secs(),
                    self.qemu_status()?
                )));
            }
            thread::sleep(POLL);
        }
        println!("vm: the guest answers again");
        Ok(())
    }

    /// Boots the disk after a hibernation, with the TPM unlock check on the encrypted disk.
    fn boot_resumed(&mut self, encrypted: bool) -> Result<Guest, StepError> {
        let user = self.boot_installed()?;
        if encrypted {
            self.check_unlocked_without_prompt("resume")?;
        }
        Ok(user)
    }

    fn check_same_boot(&mut self, user: &Guest, awake: &Awake) -> Result<(), StepError> {
        let boot_id = user.run("cat /proc/sys/kernel/random/boot_id")?;
        if boot_id.trim() != awake.marker.boot_id() {
            return Err(StepError::Check(format!(
                "the guest started fresh instead of waking: boot id {}, before sleeping {}",
                boot_id.trim(),
                awake.marker.boot_id()
            )));
        }
        let marker = awake.marker.pid();
        user.run(&format!("test -d /proc/{marker}"))
            .map_err(|_| StepError::Check(format!("the marker process {marker} is gone")))?;
        Ok(())
    }

    /// Checks in the kernel log that the last suspend used `mode` and lasted at least
    /// `ASLEEP_MINIMUM`, so the key press woke the guest and nothing earlier did.
    fn check_slept(&mut self, user: &Guest, mode: Mode) -> Result<(), StepError> {
        let lines = user.run(&sudo(
            "journalctl -k -b -o short-unix --no-pager --grep 'PM: suspend (entry|exit)'",
        ))?;
        self.write("suspend-journal.txt", &lines)?;
        let slept = asleep_seconds(&lines, mode).ok_or_else(|| {
            StepError::Check(format!(
                "the kernel log has no suspend entry ({}) followed by an exit: {lines:?}",
                mode.name()
            ))
        })?;
        if slept < ASLEEP_MINIMUM.as_secs_f64() {
            return Err(StepError::Check(format!(
                "the kernel slept {slept:.1} s, less than {} s, so something woke it before the key",
                ASLEEP_MINIMUM.as_secs()
            )));
        }
        println!("vm: the kernel slept {slept:.1} s with {}", mode.name());
        Ok(())
    }

    /// Checks that plasmashell and kwin_wayland kept their pids and that the user services run.
    fn check_session(&mut self, user: &Guest, awake: &Awake, label: &str) -> Result<(), StepError> {
        let now = user.run(&SESSION_PIDS.replace("{user}", GUEST_USER))?;
        if now.trim() != awake.session {
            return Err(StepError::Check(format!(
                "plasmashell or kwin_wayland changed pid while the guest slept: {now:?}, before {:?}",
                awake.session
            )));
        }
        self.wait_until(
            &format!("the user services {USER_SERVICES} are active"),
            DESKTOP_TIMEOUT,
            || {
                run_succeeds(
                    user,
                    &format!("systemctl --user is-active --quiet {USER_SERVICES}"),
                )
            },
        )?;
        self.screenshot(&format!("{label}.png"))?;
        println!("vm: the session and the user services kept running");
        Ok(())
    }
}

/// A command that returns at once and runs `systemctl <action>` three seconds later, so the
/// SSH call ends before the guest sleeps. With `systemctl --no-block`, the guest can sleep first.
fn later(action: &str) -> String {
    format!(
        "systemd-run --quiet --on-active=3 --timer-property=AccuracySec=100ms systemctl {action}"
    )
}

/// The time between the last `PM: suspend entry (<mode>)` line of `journalctl -o short-unix`
/// and the `PM: suspend exit` line after it, in seconds.
fn asleep_seconds(lines: &str, mode: Mode) -> Option<f64> {
    let wanted = format!("PM: suspend entry ({})", mode.name());
    let mut entry = None;
    let mut slept = None;
    for line in lines.lines() {
        let Some((time, text)) = line.split_once(' ') else {
            continue;
        };
        let Ok(time) = time.parse::<f64>() else {
            continue;
        };
        if text.contains("PM: suspend entry") {
            entry = text.contains(&wanted).then_some(time);
        } else if text.contains("PM: suspend exit") {
            slept = entry.take().map(|entry| time - entry);
        }
    }
    slept
}

#[cfg(test)]
mod tests {
    use super::{Mode, asleep_seconds};

    #[test]
    fn the_time_asleep_is_that_of_the_last_suspend_in_the_mode() {
        let lines = "1766000000.100000 guest kernel: PM: suspend entry (s2idle)\n\
                     1766000003.000000 guest kernel: PM: suspend exit\n\
                     1766000100.250000 guest kernel: PM: suspend entry (s2idle)\n\
                     1766000131.750000 guest kernel: PM: suspend exit\n";
        assert_eq!(asleep_seconds(lines, Mode::S2idle), Some(31.5));
    }

    #[test]
    fn a_suspend_in_another_mode_or_without_exit_does_not_count() {
        let deep = "1766000000.0 guest kernel: PM: suspend entry (deep)\n\
                    1766000040.0 guest kernel: PM: suspend exit\n";
        assert_eq!(asleep_seconds(deep, Mode::S2idle), None);
        assert_eq!(asleep_seconds(deep, Mode::Deep), Some(40.0));
        assert_eq!(
            asleep_seconds(
                "1766000000.0 guest kernel: PM: suspend entry (s2idle)\n",
                Mode::S2idle
            ),
            None
        );
    }
}
