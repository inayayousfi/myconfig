//! Linux: the `ai` config package through GNU Stow, plus links for each agent.
use std::{fs, path::Path};

use xshell::cmd;

use crate::{
    Applied, Context, Footprint, Module, ModuleResult, Need, Package, ServiceScope,
    deploy::verify_package,
    support::{
        agent_tool_path, configure_input_access, input_access_settings, require_executable,
        require_programs, user_runtime_directory, verify_input_access,
    },
};

pub struct AgentConfigStowed {
    /// Runs ydotool as a user service for virtual keyboard and pointer input.
    pub ydotool: bool,
}

const INSTRUCTION_LINKS: [&str; 4] = [
    ".config/opencode/AGENTS.md",
    ".fx/AGENTS.md",
    ".gemini/AGENTS.md",
    ".pi/agent/AGENTS.md",
];

pub(crate) fn link_agent_config(ctx: &Context) -> ModuleResult {
    let home = ctx.home;
    let skills = home.join(".agents/skills");
    let instructions = home.join(".agents/AGENTS.md");
    if !skills.is_dir() || !instructions.is_file() {
        return Err("agent skills or global AGENTS.md were not stowed".into());
    }
    let claude_skills = home.join(".claude/skills");
    for entry in fs::read_dir(&skills)? {
        let entry = entry?;
        if entry.path().is_dir() {
            ctx.link(
                &claude_skills.join(entry.file_name()),
                &Path::new("../../.agents/skills").join(entry.file_name()),
            )?;
        }
    }
    for relative in INSTRUCTION_LINKS {
        ctx.link(&home.join(relative), &instructions)?;
    }
    Ok(())
}

pub(crate) fn configure_fx_playwright(ctx: &Context) -> ModuleResult {
    let config = ctx.home.join(".fx/mcp.json");
    let contents = match fs::read(&config) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => b"{}".to_vec(),
        Err(error) => return Err(error.into()),
    };
    let program = ctx.home.join(".bun/bin/playwright-mcp");
    let expression = ".mcp = ((.mcpServers // {}) + (.mcp // {})) | .mcp.playwright = {\"type\": \"stdio\", \"command\": [$command, \"--headless\"], \"enabled\": true} | del(.mcpServers)";
    let updated = ctx.read_with_input(
        cmd!(ctx.shell, "jq --arg command {program} {expression}"),
        &contents,
    )?;
    ctx.write_file(&config, format!("{updated}\n").as_bytes(), false)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&config, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// Antigravity's MCP configuration: the current one with the shared servers it lacks. A
/// server that is already there stays as it is, because `agy mcp disable` edits it.
fn antigravity_mcp(home: &Path, current: &[u8]) -> ModuleResult<serde_json::Value> {
    // Antigravity creates the file empty.
    let mut config: serde_json::Value = if current.trim_ascii().is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_slice(current)?
    };
    let servers = config
        .as_object_mut()
        .ok_or("Antigravity's MCP configuration is not a JSON object")?
        .entry("mcpServers")
        .or_insert_with(|| serde_json::json!({}))
        .as_object_mut()
        .ok_or("mcpServers in Antigravity's MCP configuration is not a JSON object")?;
    for (name, server) in super::shared_mcp_servers(home)? {
        servers.entry(name).or_insert(server);
    }
    Ok(config)
}

const ANTIGRAVITY_MCP: &str = ".gemini/config/mcp_config.json";

fn read_antigravity_mcp(home: &Path) -> ModuleResult<Vec<u8>> {
    match fs::read(home.join(ANTIGRAVITY_MCP)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        contents => Ok(contents?),
    }
}

pub(crate) fn configure_antigravity(ctx: &Context) -> ModuleResult {
    let config = antigravity_mcp(ctx.home, &read_antigravity_mcp(ctx.home)?)?;
    let contents = format!("{}\n", serde_json::to_string_pretty(&config)?);
    ctx.write_file(&ctx.home.join(ANTIGRAVITY_MCP), contents.as_bytes(), false)
}

fn verify_antigravity(ctx: &Context) -> ModuleResult {
    let current = read_antigravity_mcp(ctx.home)?;
    let wanted = antigravity_mcp(ctx.home, &current)?;
    if serde_json::from_slice::<serde_json::Value>(&current).ok() != Some(wanted) {
        return Err("Antigravity lacks a shared MCP server".into());
    }
    Ok(())
}

fn wait_for_ydotool_socket(ctx: &Context) -> ModuleResult {
    let socket = ctx
        .shell
        .var_os("YDOTOOL_SOCKET")
        .filter(|value| !value.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or(user_runtime_directory(ctx)?.join(".ydotool_socket"));
    for _ in 0..20 {
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileTypeExt;
            if fs::metadata(&socket).is_ok_and(|metadata| metadata.file_type().is_socket()) {
                return Ok(());
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err(format!("ydotool did not create its socket: {}", socket.display()).into())
}

impl Module for AgentConfigStowed {
    fn name(&self) -> &'static str {
        "agent-config"
    }

    fn needs(&self) -> &'static [Need] {
        &[
            Need::Hard("base"),
            Need::Hard("cli"),
            Need::Hard("runtimes"),
            Need::Hard("agents-packages"),
        ]
    }

    fn footprint(&self, ctx: &Context) -> Footprint {
        let mut footprint = Footprint {
            packages: vec![Package::Jq, Package::Python],
            settings: Vec::new(),
        };
        if self.ydotool {
            footprint.packages.push(Package::Ydotool);
            footprint.settings = input_access_settings(ctx);
        }
        footprint
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        let sh = ctx.shell;
        ctx.deploy_config("ai")?;
        let _bun = sh.push_env("BUN_INSTALL", ctx.home.join(".bun"));
        let _path = sh.push_env("PATH", agent_tool_path(ctx)?);
        if ctx.find_program("opencode").is_ok() {
            ctx.read(cmd!(sh, "opencode debug config"))?;
        }
        link_agent_config(ctx)?;
        require_programs(ctx, &["jq"])?;
        configure_fx_playwright(ctx)?;
        configure_antigravity(ctx)?;
        let helper = ctx.home.join(".local/bin/claude-config-helper");
        require_executable(&helper)?;
        super::record_mcp_servers(ctx)?;
        ctx.run(cmd!(sh, "{helper} mcp apply"))?;

        if self.ydotool {
            require_programs(ctx, &["ydotool", "systemctl"])?;
            configure_input_access(ctx, "ydotool")?;
            ctx.reload_user_manager()?;
            ctx.enable_service("ydotool.service", ServiceScope::User)?;
            if ctx.user_manager_has_group("input")? && ctx.user_manager_has_group("uinput")? {
                if ctx.restart_service("ydotool.service", ServiceScope::User)? == Applied::Now {
                    wait_for_ydotool_socket(ctx)?;
                }
            } else {
                ctx.note("Log out and back in before ydotool can access uinput");
            }
        }
        Ok(())
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        verify_package(ctx, "ai")?;
        let instructions = ctx.home.join(".agents/AGENTS.md");
        for relative in INSTRUCTION_LINKS {
            let link = ctx.home.join(relative);
            if fs::read_link(&link)? != instructions {
                return Err(format!(
                    "{} does not point to {}",
                    link.display(),
                    instructions.display()
                )
                .into());
            }
        }
        for entry in fs::read_dir(ctx.home.join(".agents/skills"))? {
            let entry = entry?;
            if entry.path().is_dir()
                && !ctx
                    .home
                    .join(".claude/skills")
                    .join(entry.file_name())
                    .is_dir()
            {
                return Err(format!("Claude is missing the skill {:?}", entry.file_name()).into());
            }
        }
        verify_antigravity(ctx)?;
        require_executable(&ctx.home.join(".local/bin/claude-config-helper"))?;
        if self.ydotool {
            verify_input_access(ctx, "ydotool")?;
            ctx.run(cmd!(
                ctx.shell,
                "systemctl --user --quiet is-enabled ydotool.service"
            ))?;
        }
        Ok(())
    }

    fn remove(&self, _ctx: &Context) -> ModuleResult {
        Ok(())
    }
}
