//! What every InayOS program that works on a machine shares: running commands, reading and
//! writing the system's files, and talking to the person. Nothing here records a change;
//! `crates/modules` does that for what `inayos-setup` installs.
mod administrator;
pub mod adwaita_cursor;
pub mod claude;
mod files;
mod interaction;
mod plain;
mod programs;
pub mod proton;
pub mod signed_kernel;
mod snapshot;
mod sudo;
mod system;

pub use administrator::{
    is_administrator, powershell, powershell_7, powershell_quote, restart_elevated, run_elevated,
};
pub use files::{
    agent_tool_path, config_home, install_system_file, read_system_bytes, read_system_file,
    temporary_path,
};
pub use interaction::{Event, Interaction, Step, Unanswered};
pub use plain::{Plain, QUESTION_END};
pub use programs::find_program;
pub use snapshot::{Snapshot, remove_user_path, set_executable, symlink};
pub use sudo::Session;
pub use system::{RunMode, System};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type SystemResult<T = ()> = Result<T, Error>;
