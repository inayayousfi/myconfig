//! `inayos-low-battery`: warns again and again while the battery is low and nothing charges it.
//!
//! It runs for the length of a desktop session and asks UPower, which also powers the system
//! off when the battery is nearly empty, so both read the same percentage. It exits at once
//! on a machine without a battery.
mod alert;

use std::{
    process::{Command, ExitCode},
    thread,
    time::Duration,
};

use alert::{Reading, Reminder};

/// How often it reads the battery.
const EVERY: Duration = Duration::from_secs(30);

/// UPower's summary of the batteries that power the computer.
fn read() -> Result<Reading, String> {
    let output = Command::new("busctl")
        .args([
            "get-property",
            "org.freedesktop.UPower",
            "/org/freedesktop/UPower/devices/DisplayDevice",
            "org.freedesktop.UPower.Device",
            "IsPresent",
            "State",
            "Percentage",
        ])
        .output()
        .map_err(|error| format!("could not start busctl: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Reading::parse(&text).ok_or_else(|| format!("UPower answered {text:?}"))
}

/// Shows a warning in place of the previous one, and returns its number.
fn show(percentage: u8, previous: Option<&str>) -> Option<String> {
    // A notification that is only replaced does not pop up again.
    if let Some(previous) = previous {
        close(previous);
    }
    let output = Command::new("notify-send")
        .args([
            "--app-name=InayOS",
            "--urgency=critical",
            "--icon=battery-caution",
            "--print-id",
        ])
        .arg(format!("Battery at {percentage} %"))
        .arg("Plug in the charger. The computer turns off at 2 %.")
        .output();
    match output {
        Ok(output) if output.status.success() => {
            Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
        }
        Ok(output) => {
            eprintln!("notify-send failed: {}", output.status);
            None
        }
        Err(error) => {
            eprintln!("could not start notify-send: {error}");
            None
        }
    }
}

/// Closes a warning. One that the person already closed is not an error.
fn close(id: &str) {
    let result = Command::new("busctl")
        .args([
            "--user",
            "--quiet",
            "call",
            "org.freedesktop.Notifications",
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications",
            "CloseNotification",
            "u",
            id,
        ])
        .output();
    if let Err(error) = result {
        eprintln!("could not start busctl: {error}");
    }
}

fn main() -> ExitCode {
    let mut reminder = Reminder::default();
    let mut shown: Option<String> = None;
    loop {
        match read() {
            Ok(reading) if !reading.present => return ExitCode::SUCCESS,
            Ok(reading) => {
                if !reading.low()
                    && let Some(id) = shown.take()
                {
                    close(&id);
                }
                if reminder.due(&reading, EVERY) {
                    shown = show(reading.percentage, shown.as_deref());
                }
            }
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        }
        thread::sleep(EVERY);
    }
}
