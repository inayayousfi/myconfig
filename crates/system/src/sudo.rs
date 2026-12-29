//! Keeps one sudo permission alive for the whole run on Linux.
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use crate::SystemResult;

/// Refreshes the sudo timestamp every 60 seconds until dropped.
pub struct Session {
    stop: Option<mpsc::Sender<()>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Session {
    /// Windows asks for administrator rights at each step instead.
    const NEEDED: bool = !cfg!(windows);

    fn keep_alive() -> Self {
        let (stop, received) = mpsc::channel();
        let worker = thread::spawn(move || {
            // Dropping the session disconnects the channel, which ends the loop.
            while matches!(
                received.recv_timeout(Duration::from_secs(60)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                let refreshed = Command::new("sudo")
                    .args(["-n", "true"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                if !refreshed.is_ok_and(|status| status.success()) {
                    break;
                }
            }
        });
        Self {
            stop: Some(stop),
            worker: Some(worker),
        }
    }

    fn none() -> Self {
        Self {
            stop: None,
            worker: None,
        }
    }

    /// Asks for the password in the terminal, as `sudo -v` does by itself.
    pub fn start_interactive() -> SystemResult<Self> {
        if !Self::NEEDED {
            return Ok(Self::none());
        }
        if !Command::new("sudo").arg("-v").status()?.success() {
            return Err("sudo did not grant permission".into());
        }
        Ok(Self::keep_alive())
    }

    /// Whether sudo already has a valid permission, so no password is needed.
    pub fn cached() -> bool {
        !Self::NEEDED
            || Command::new("sudo")
                .args(["-n", "true"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
    }

    /// Whether sudo keeps `SYSTEMD_OFFLINE` for a command, as installer mode asks it to.
    pub fn preserves_offline() -> bool {
        !Self::NEEDED
            || Command::new("sudo")
                .args(["-n", "--preserve-env=SYSTEMD_OFFLINE", "true"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
    }

    /// Starts the permission with a password typed into the screen.
    pub fn start_with_password(password: &str) -> SystemResult<Self> {
        if !Self::NEEDED {
            return Ok(Self::none());
        }
        let mut child = Command::new("sudo")
            .args(["-S", "-v", "-p", ""])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        if let Some(mut input) = child.stdin.take() {
            input.write_all(format!("{password}\n").as_bytes())?;
        }
        if !child.wait()?.success() {
            return Err("sudo rejected the password".into());
        }
        Ok(Self::keep_alive())
    }

    /// Keeps an already valid permission alive.
    pub fn start_cached() -> Self {
        if Self::NEEDED {
            Self::keep_alive()
        } else {
            Self::none()
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
