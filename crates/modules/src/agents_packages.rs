//! Coding agents, with the packages and browser tools they use.
use xshell::cmd;

use crate::{
    Context, Footprint, Module, ModuleResult, Need, Package, Update,
    support::{agent_tool_path, require_executable, verify_packages, with_temporary_directory},
};

pub struct AgentsPackages {
    /// Packages only this profile needs, such as `ydotool` or the WSL SSH agent.
    pub extra: &'static [Package],
}

const PACKAGES: &[Package] = &[
    Package::Lsof,
    Package::AtSpi2Core,
    Package::Libxcomposite,
    Package::Libxdamage,
    Package::Libxrandr,
    Package::Libxkbcommon,
];

/// Global Bun packages, with the command each one installs.
const BUN_PACKAGES: [(&str, &str); 2] = [
    ("@playwright/mcp", "playwright-mcp"),
    ("@earendil-works/pi-coding-agent", "pi"),
];

/// Anthropic's installer puts claude in ~/.local/bin, and Claude Code updates itself.
fn install_claude(ctx: &Context) -> ModuleResult {
    let sh = ctx.shell;
    let claude = ctx.home.join(".local/bin/claude");
    if claude.exists() {
        return Ok(());
    }
    let installer = ctx
        .read(cmd!(sh, "curl -fsSL https://claude.ai/install.sh"))
        .map_err(|error| format!("could not download the Claude Code installer: {error}"))?;
    ctx.created(&claude, false)?;
    // The installer keeps the real binaries there, and ~/.local/bin/claude links to them.
    let versions = ctx.home.join(".local/share/claude");
    if !versions.exists() {
        ctx.created(&versions, false)?;
    }
    ctx.run(cmd!(sh, "bash -c {installer}"))
        .map_err(|error| format!("the Claude Code installer failed: {error}"))?;
    require_executable(&claude)
}

/// Google's installer puts agy, the Antigravity CLI, in ~/.local/bin, and agy updates itself.
fn install_antigravity(ctx: &Context) -> ModuleResult {
    let sh = ctx.shell;
    let bin = ctx.home.join(".local/bin");
    let agy = bin.join("agy");
    if agy.exists() {
        return Ok(());
    }
    let installer = ctx
        .read(cmd!(
            sh,
            "curl -fsSL https://antigravity.google/cli/install.sh"
        ))
        .map_err(|error| format!("could not download the Antigravity installer: {error}"))?;
    ctx.created(&agy, false)?;
    // The installer edits the shell files of HOME, whatever PATH holds. The deployed Zsh
    // configuration already puts ~/.local/bin on PATH, so it gets a temporary HOME.
    with_temporary_directory("antigravity", |home| {
        ctx.run(cmd!(sh, "bash -c {installer} install.sh --dir {bin}").env("HOME", home))
    })
    .map_err(|error| format!("the Antigravity installer failed: {error}"))?;
    require_executable(&agy)
}

/// Runs a command with the agents' folders on PATH.
fn run_agent_tool(ctx: &Context, program: &str, arguments: &[&str]) -> ModuleResult {
    let sh = ctx.shell;
    let _bun = sh.push_env("BUN_INSTALL", ctx.home.join(".bun"));
    let _path = sh.push_env("PATH", agent_tool_path(ctx)?);
    ctx.run_in_terminal(cmd!(sh, "{program} {arguments...}"))
}

fn install_chromium(ctx: &Context) -> ModuleResult {
    let playwright_cli = AgentsPackages::playwright_cli(ctx);
    ctx.run(cmd!(
        ctx.shell,
        "{playwright_cli} install --only-shell chromium"
    ))
}

/// The updates of the agents and their tools, each with the program it needs on PATH.
const UPDATES: [(&str, Update); 4] = [
    (
        "bun",
        Update {
            name: "global Bun packages",
            run: |ctx| run_agent_tool(ctx, "bun", &["update", "--global"]),
        },
    ),
    (
        "claude",
        Update {
            name: "Claude Code",
            run: |ctx| run_agent_tool(ctx, "claude", &["update"]),
        },
    ),
    (
        "pi",
        Update {
            name: "Pi and its extensions",
            // Without --no-approve, the files of the project it runs in take part.
            run: |ctx| run_agent_tool(ctx, "pi", &["update", "--all", "--no-approve"]),
        },
    ),
    (
        "agy",
        Update {
            name: "Antigravity",
            run: |ctx| run_agent_tool(ctx, "agy", &["update"]),
        },
    ),
];

impl AgentsPackages {
    fn packages(&self) -> Vec<Package> {
        [PACKAGES, self.extra].concat()
    }

    fn playwright_cli(ctx: &Context) -> std::path::PathBuf {
        ctx.home
            .join(".bun/install/global/node_modules/.bin/playwright")
    }
}

impl Module for AgentsPackages {
    fn name(&self) -> &'static str {
        "agents-packages"
    }

    fn needs(&self) -> &'static [Need] {
        &[Need::Hard("base"), Need::Hard("runtimes")]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint {
            packages: [self.packages(), vec![Package::Bun]].concat(),
            settings: Vec::new(),
        }
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        let sh = ctx.shell;
        ctx.install_packages(&self.packages())?;
        let bun = ctx.home.join(".bun");
        let _bun = sh.push_env("BUN_INSTALL", &bun);
        let _path = sh.push_env("PATH", agent_tool_path(ctx)?);
        install_claude(ctx)?;
        install_antigravity(ctx)?;
        let mut packages = Vec::new();
        for (package, command) in BUN_PACKAGES {
            let directory = bun.join("install/global/node_modules").join(package);
            if !directory.exists() {
                ctx.created(&directory, false)?;
                ctx.created(&bun.join("bin").join(command), false)?;
            }
            packages.push(format!("{package}@latest"));
        }
        ctx.run(cmd!(sh, "bun add --global {packages...}"))?;
        require_executable(&bun.join("bin/pi"))?;

        let playwright_cli = Self::playwright_cli(ctx);
        require_executable(&playwright_cli)?;
        let browsers = ctx.home.join(".cache/ms-playwright");
        if !browsers.exists() {
            ctx.created(&browsers, false)?;
        }
        install_chromium(ctx)
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        let sh = ctx.shell;
        verify_packages(ctx, &self.packages())?;
        require_executable(&ctx.home.join(".local/bin/agy"))?;
        let bun = ctx.home.join(".bun");
        let _bun = sh.push_env("BUN_INSTALL", &bun);
        let _path = sh.push_env("PATH", agent_tool_path(ctx)?);
        require_executable(&Self::playwright_cli(ctx))?;
        let module = bun.join("install/global/node_modules/playwright");
        let script = "const { chromium } = require(process.env.INAYOS_PLAYWRIGHT_MODULE); const browser = await chromium.launch({ headless: true }); await browser.close();";
        ctx.run(cmd!(sh, "bun -e {script}").env("INAYOS_PLAYWRIGHT_MODULE", module))
    }

    fn remove(&self, ctx: &Context) -> ModuleResult {
        let sh = ctx.shell;
        let bun = ctx.home.join(".bun");
        // Bun also lists each package in its global manifest, so let Bun take them out.
        let packages: Vec<&str> = BUN_PACKAGES
            .iter()
            .map(|(package, _)| *package)
            .filter(|package| {
                let directory = bun.join("install/global/node_modules").join(package);
                ctx.was_created(&directory) && directory.exists()
            })
            .collect();
        if packages.is_empty() {
            return Ok(());
        }
        let _bun = sh.push_env("BUN_INSTALL", &bun);
        let _path = sh.push_env("PATH", agent_tool_path(ctx)?);
        ctx.run(cmd!(sh, "bun remove --global {packages...}"))
    }

    fn updates(&self, ctx: &Context) -> ModuleResult<Vec<Update>> {
        let _path = ctx.shell.push_env("PATH", agent_tool_path(ctx)?);
        let mut updates: Vec<Update> = UPDATES
            .into_iter()
            .filter(|(program, _)| ctx.find_program(program).is_ok())
            .map(|(_, update)| update)
            .collect();
        // Each Playwright version wants its own Chromium, so this follows the Bun packages.
        if Self::playwright_cli(ctx).exists() {
            updates.push(Update {
                name: "Chromium for Playwright",
                run: install_chromium,
            });
        }
        Ok(updates)
    }
}
