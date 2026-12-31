//! The coding agents and their tools, which update themselves.
use std::path::PathBuf;

use inayos_system::{System, SystemResult, agent_tool_path};
use xshell::cmd;

use crate::Update;

/// Whether `program` is on PATH or in the agents' folders.
fn found(system: &System, program: &str) -> SystemResult<bool> {
    let _path = system.shell.push_env("PATH", agent_tool_path(system)?);
    Ok(system.find_program(program).is_ok())
}

/// Runs a command with the agents' folders on PATH.
fn run(system: &System, program: &str, arguments: &[&str]) -> SystemResult {
    let sh = system.shell;
    let _bun = sh.push_env("BUN_INSTALL", system.home.join(".bun"));
    let _path = sh.push_env("PATH", agent_tool_path(system)?);
    system.run_in_terminal(cmd!(sh, "{program} {arguments...}"))
}

fn playwright(system: &System) -> PathBuf {
    system
        .home
        .join(".bun/install/global/node_modules/.bin/playwright")
}

pub const BUN_PACKAGES: Update = Update {
    name: "bun-packages",
    sudo: false,
    title: "Global Bun packages",
    present: |system| found(system, "bun"),
    run: |system| run(system, "bun", &["update", "--global"]),
};

pub const CLAUDE_CODE: Update = Update {
    name: "claude",
    sudo: false,
    title: "Claude Code",
    present: |system| found(system, "claude"),
    run: |system| run(system, "claude", &["update"]),
};

pub const PI: Update = Update {
    name: "pi",
    sudo: false,
    title: "Pi and its extensions",
    present: |system| found(system, "pi"),
    // Without --no-approve, the files of the project it runs in take part.
    run: |system| run(system, "pi", &["update", "--all", "--no-approve"]),
};

fn update_antigravity(system: &System) -> SystemResult {
    run(system, "agy", &["update"])?;
    // The shared server and the Remote Control daemon keep the previous binary in memory.
    run(system, "agy", &["server", "restart", "--wait"])?;
    let unit = system
        .home
        .join(".config/systemd/user/antigravity-cli-daemon.service");
    if unit.exists() && system.find_program("systemctl").is_ok() {
        let sh = system.shell;
        system.run_in_terminal(cmd!(
            sh,
            "systemctl --user try-restart antigravity-cli-daemon.service"
        ))?;
    }
    Ok(())
}

pub const ANTIGRAVITY: Update = Update {
    name: "antigravity",
    sudo: false,
    title: "Antigravity",
    present: |system| found(system, "agy"),
    run: update_antigravity,
};

/// Each Playwright version wants its own Chromium, so this follows the Bun packages.
pub const CHROMIUM: Update = Update {
    name: "chromium",
    sudo: false,
    title: "Chromium for Playwright",
    present: |system| Ok(playwright(system).exists()),
    run: |system| {
        let playwright = playwright(system);
        system.run(cmd!(
            system.shell,
            "{playwright} install --only-shell chromium"
        ))
    },
};
