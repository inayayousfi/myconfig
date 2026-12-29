# Agent configuration

This document describes the `agent-config` module, `crates/modules/src/agent_config` for Linux and `crates/windows-modules/src/agent_config.rs` for Windows. It gives the coding agents one set of instructions, skills, settings and MCP servers.

The MCP servers that the agents share are listed in `dotfiles/assets/agent-config/mcp-servers.json`. The module gives them to Claude through Claude's own commands, and skips a server whose program is not installed. On Linux, it also adds them to Antigravity's `~/.gemini/config/mcp_config.json`, where a server that is already there stays as it is. Antigravity reads the shared skills from `~/.agents/skills` by itself.
