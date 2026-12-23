//! The shared agent instructions, skills, Claude settings and MCP servers.
mod copied;
mod stowed;

pub use copied::AgentConfigCopied;
pub use stowed::AgentConfigStowed;
#[cfg(all(test, unix))]
pub(crate) use stowed::{configure_antigravity, configure_fx_playwright, link_agent_config};

use std::path::Path;

use embedded_dotfiles::AI;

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
        serde_json::from_slice(AI._config.claude_config_helper.mcp_servers_json.content)?;
    servers.values_mut().for_each(|server| fill(server, home));
    Ok(servers)
}

/// Records the MCP servers before the helper changes them, so `remove` puts them back.
fn record_mcp_servers(ctx: &Context) -> ModuleResult {
    for (name, _) in shared_mcp_servers(ctx.home)? {
        ctx.record_setting(Setting::ClaudeMcpServer { name })?;
    }
    Ok(())
}
