//! `inayos-windows-update`: updates the Windows programs in one administrator window, then
//! moves the shortcuts that their installers put back on the shared desktops.
use std::{path::PathBuf, process::ExitCode};

use clap::Parser;
use inayos_shared_desktop::{move_items, shared_items, user_desktop};
use inayos_system::{Plain, System, SystemResult, is_administrator, restart_elevated};
use inayos_update_core::{Report, Update, WINGET, check_names, finish, home, run};
use xshell::Shell;

const UPDATES: &[Update] = &[WINGET, SHORTCUTS];

/// The newer shortcut replaces the one on your desktop.
const SHORTCUTS: Update = Update {
    name: "desktop-shortcuts",
    title: "Desktop shortcuts",
    sudo: false,
    present: |_| Ok(true),
    run: |system| {
        let desktop = user_desktop(system)?;
        let replace: Vec<PathBuf> = shared_items(&desktop)?
            .into_iter()
            .map(|(from, _)| from)
            .collect();
        move_items(&desktop, &replace, &mut |_| Ok(()))
    },
};

#[derive(Parser)]
#[command(about = "Updates the Windows programs, then moves their new shortcuts to your desktop")]
struct Arguments {
    /// Updates only these: system, desktop-shortcuts. Without a name, updates everything.
    names: Vec<String>,
    /// Marks the administrator window that this program opened.
    #[arg(long, hide = true)]
    elevated: bool,
}

/// Winget's installers would each ask for administrator rights, and so would moving the
/// shortcuts, so one administrator process does everything.
fn update(arguments: &Arguments) -> SystemResult<Option<Report>> {
    // A wrong name shows here, not in a window that asks for rights first.
    check_names(UPDATES, &arguments.names)?;
    let shell = Shell::new()?;
    let home = home()?;
    let system = System::new(&shell, &home, &Plain);
    if arguments.elevated || is_administrator(&system)? {
        return run(UPDATES, &arguments.names, false);
    }
    let mut again = vec!["--elevated"];
    again.extend(arguments.names.iter().map(String::as_str));
    println!("Updating in an administrator window");
    restart_elevated(&system, &again)?;
    println!("Everything is up to date");
    Ok(None)
}

fn main() -> ExitCode {
    if !cfg!(windows) {
        eprintln!("error: inayos-windows-update requires Windows");
        return ExitCode::FAILURE;
    }
    let arguments = Arguments::parse();
    let result = update(&arguments);
    let failed = !matches!(&result, Ok(None) | Ok(Some(Report { failed: false, .. })));
    let code = finish(result);
    if arguments.elevated && failed {
        // The window closes with this process, so the person reads the failures first.
        eprintln!("Press Enter to close this window.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    code
}
