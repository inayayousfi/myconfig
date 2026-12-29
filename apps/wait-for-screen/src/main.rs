//! `inayos-wait-for-screen`: ends once a login screen or a desktop stays up, so a changed
//! system counts as working. The boot guard's confirmation service runs it.
#[cfg(unix)]
mod run {
    use std::{
        process::ExitCode,
        thread,
        time::{Duration, Instant},
    };

    use clap::Parser;
    use inayos_guard::{screen, system::RealSystem};

    /// How long a changed system has to show a screen.
    const LIMIT: Duration = Duration::from_secs(180);
    /// How long a screen must stay up: a login screen that crashes comes back for a moment.
    const STAYS: Duration = Duration::from_secs(10);

    /// Waits until a login screen or a desktop stays up, and fails after 3 minutes without
    /// one.
    #[derive(Parser)]
    struct Arguments;

    pub fn main() -> ExitCode {
        Arguments::parse();
        let start = Instant::now();
        let mut since = None;
        while start.elapsed() < LIMIT {
            if screen::is_up(&RealSystem) {
                if since.get_or_insert_with(Instant::now).elapsed() >= STAYS {
                    return ExitCode::SUCCESS;
                }
            } else {
                since = None;
            }
            thread::sleep(Duration::from_secs(1));
        }
        eprintln!(
            "inayos-wait-for-screen: no login screen or desktop came up in {} seconds",
            LIMIT.as_secs()
        );
        ExitCode::FAILURE
    }
}

#[cfg(unix)]
fn main() -> std::process::ExitCode {
    run::main()
}

/// The guard runs on Linux only. Other targets build this so the workspace check covers them.
#[cfg(not(unix))]
fn main() -> std::process::ExitCode {
    eprintln!("inayos-wait-for-screen runs only on Linux");
    std::process::ExitCode::FAILURE
}
