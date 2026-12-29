//! `inayos-rollback`: puts the InayOS system on the disk back to one of its snapshots, from
//! the live USB system.
#[cfg(target_os = "linux")]
mod rollback;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    rollback::run(clap::Parser::parse())
}

/// The live USB system is Linux. Other targets build this so the workspace check covers them.
#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("inayos-rollback runs only on Linux");
    std::process::ExitCode::FAILURE
}
