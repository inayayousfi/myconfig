//! The settings that only Windows has. `state.json` names them on every platform, and the
//! Windows platform reads and changes them.
use super::Kind;
use crate::{Context, ModuleResult, Setting};

pub(super) struct Windows<'a>(pub &'a Setting);

impl Kind for Windows<'_> {
    fn describe(&self) -> String {
        match self.0 {
            Setting::UserEnvironment { name } => format!("user environment variable {name}"),
            Setting::RegistryValue { key, name } => format!("registry {key} {name}"),
            Setting::MachinePathEntry { entry } => format!("machine PATH entry {entry}"),
            Setting::ControlledFolderAccessApp { path } => {
                format!("Controlled Folder Access allowed app {path}")
            }
            _ => "taskbar auto-hide".to_owned(),
        }
    }

    fn read(&self, ctx: &Context) -> ModuleResult<Option<String>> {
        ctx.platform().setting(self.0)?.read(ctx)
    }

    fn write(&self, ctx: &Context, value: &str) -> ModuleResult {
        ctx.platform().setting(self.0)?.write(ctx, value)
    }

    fn delete(&self, ctx: &Context) -> ModuleResult {
        ctx.platform().setting(self.0)?.delete(ctx)
    }

    fn presence(&self) -> bool {
        matches!(
            self.0,
            Setting::MachinePathEntry { .. } | Setting::ControlledFolderAccessApp { .. }
        )
    }
}
