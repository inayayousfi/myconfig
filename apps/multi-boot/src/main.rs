//! InayOS Multi-Boot: restarts the computer once into another system, or into InayOS as it
//! was before the last update, with two clicks.
#[cfg(target_os = "linux")]
mod machine;
#[cfg(target_os = "linux")]
mod systems;
#[cfg(target_os = "linux")]
mod window;

#[cfg(target_os = "linux")]
#[derive(clap::Parser)]
#[command(name = "inayos-multi-boot", version, about)]
struct Arguments {
    #[command(subcommand)]
    command: Option<Command>,
}

#[cfg(target_os = "linux")]
#[derive(clap::Subcommand)]
enum Command {
    /// Makes a system the next start, once, without restarting. The window runs this as root.
    #[command(hide = true)]
    Choose { target: systems::Target },
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use clap::Parser as _;

    let result = match Arguments::parse().command {
        Some(Command::Choose { target }) => machine::choose(&target),
        None => window::run().map_err(|error| error.to_string()),
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("error: {reason}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("error: InayOS Multi-Boot runs on Linux only");
}
