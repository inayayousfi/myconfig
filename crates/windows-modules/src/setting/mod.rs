//! How Windows' own settings are read and changed. `crates/modules` names them, because
//! `state.json` stores them.
use inayos_modules::{Kind, ModuleResult, Setting};

mod controlled_folder_access_app;
mod machine_path_entry;
pub(crate) mod registry_value;
mod taskbar_auto_hide;
mod user_environment;

pub(crate) fn kind<'a>(setting: &'a Setting) -> ModuleResult<Box<dyn Kind + 'a>> {
    Ok(match setting {
        Setting::UserEnvironment { name } => Box::new(user_environment::UserEnvironment { name }),
        Setting::RegistryValue { key, name } => {
            Box::new(registry_value::RegistryValue { key, name })
        }
        Setting::MachinePathEntry { entry } => {
            Box::new(machine_path_entry::MachinePathEntry { entry })
        }
        Setting::TaskbarAutoHide => Box::new(taskbar_auto_hide::TaskbarAutoHide),
        Setting::ControlledFolderAccessApp { path } => {
            Box::new(controlled_folder_access_app::ControlledFolderAccessApp { path })
        }
        other => return Err(format!("{} is not a setting of Windows", other.describe()).into()),
    })
}
