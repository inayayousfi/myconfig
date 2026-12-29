//! The shared agent instructions, skills, Claude settings and MCP servers.
mod stowed;

pub use stowed::AgentConfigStowed;
#[cfg(all(test, unix))]
pub(crate) use stowed::{configure_antigravity, configure_fx_playwright, link_agent_config};

use std::path::Path;

use embedded_dotfiles::AGENT_CONFIG_ASSETS;

use crate::{Context, ModuleResult, Setting};

type McpServers = serde_json::Map<String, serde_json::Value>;

/// The MCP servers that the agents share, with `home` in place of `{home}`.
fn shared_mcp_servers(home: &Path) -> ModuleResult<McpServers> {
    fn fill(value: &mut serde_json::Value, home: &str) {
        match value {
            serde_json::Value::String(text) => *text = text.replace("{home}", home),
            serde_json::Value::Array(items) => items.iter_mut().for_each(|item| fill(item, home)),
            serde_json::Value::Object(fields) => {
                fields.values_mut().for_each(|field| fill(field, home));
            }
            _ => {}
        }
    }
    let home = home.to_str().ok_or("the home folder is not UTF-8")?;
    let mut servers: McpServers =
        serde_json::from_slice(AGENT_CONFIG_ASSETS.mcp_servers_json.content)?;
    servers.values_mut().for_each(|server| fill(server, home));
    Ok(servers)
}

/// Whether Claude's `stored` server already has every field of `wanted`. Claude adds fields of
/// its own.
fn holds(stored: &str, wanted: &serde_json::Value) -> ModuleResult<bool> {
    let stored: serde_json::Value = serde_json::from_str(stored)?;
    Ok(wanted.as_object().is_some_and(|fields| {
        fields
            .iter()
            .all(|(key, value)| stored.get(key) == Some(value))
    }))
}

/// Whether the program `command`, a name or a path, is on the machine.
fn installed(ctx: &Context, command: &str) -> bool {
    let path = Path::new(command);
    if path.is_absolute() {
        return path.is_file() || path.with_extension("exe").is_file();
    }
    ctx.find_program(command).is_ok()
}

/// Gives Claude the shared MCP servers whose program is installed.
pub fn apply_mcp_servers(ctx: &Context) -> ModuleResult {
    if ctx.find_program("claude").is_err() {
        ctx.note("Claude Code is not installed, so it did not get the shared MCP servers");
        return Ok(());
    }
    for (name, server) in shared_mcp_servers(ctx.home)? {
        if let Some(command) = server.get("command").and_then(serde_json::Value::as_str)
            && !installed(ctx, command)
        {
            ctx.note(&format!(
                "Skipped the MCP server {name}: {command} was not found"
            ));
            continue;
        }
        let setting = Setting::ClaudeMcpServer { name };
        if let Some(stored) = setting.read(ctx)?
            && holds(&stored, &server)?
        {
            continue;
        }
        ctx.record_setting(setting.clone())?;
        setting.write(ctx, &server.to_string())?;
    }
    Ok(())
}
