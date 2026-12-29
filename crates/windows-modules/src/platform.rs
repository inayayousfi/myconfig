//! Windows, as the platform that the modules run on.
use inayos_modules::{
    Context, Kind, ModuleResult, Package, PackageManager, Platform, Setting, state::Change,
};
use inayos_utils::{PackageSpec, resolve_package};
use xshell::cmd;

use crate::{arch_wsl, setting, shared_desktop, winget::Winget};

pub struct Windows;

impl Platform for Windows {
    fn name(&self) -> &'static str {
        "Windows"
    }

    fn packages(&self) -> &'static dyn PackageManager {
        &Winget
    }

    fn package(&self, package: Package) -> Option<PackageSpec> {
        resolve_package(package, package_catalog::WINDOWS)
    }

    fn setting<'a>(&self, setting: &'a Setting) -> ModuleResult<Box<dyn Kind + 'a>> {
        setting::kind(setting)
    }

    fn already_undone(&self, ctx: &Context, change: &Change) -> ModuleResult<bool> {
        match change {
            Change::WslDistribution { name } => Ok(!arch_wsl::distributions(ctx)?
                .iter()
                .any(|registered| registered.eq_ignore_ascii_case(name))),
            _ => Ok(false),
        }
    }

    fn undo(&self, ctx: &Context, change: &Change) -> ModuleResult {
        match change {
            Change::Moved { from, to, replaced } => {
                shared_desktop::move_back(ctx, from, to, replaced)
            }
            Change::WslDistribution { name } => {
                ctx.run(cmd!(ctx.shell, "wsl.exe --unregister {name}"))
            }
            _ => Err(format!("{} is not a change of Windows", change.describe()).into()),
        }
    }
}
