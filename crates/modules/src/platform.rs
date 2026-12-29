//! What differs between the systems that `inayos-setup` works on. Each program names its own
//! platform, so it holds the code of that one only.
use inayos_utils::{PackageSpec, resolve_package};

use crate::{
    Context, Kind, ModuleResult, Package, PackageManager, Setting,
    package_manager::{Apt, Pacman},
    state::Change,
};

pub trait Platform: Sync {
    fn name(&self) -> &'static str;

    fn packages(&self) -> &'static dyn PackageManager;

    /// How this platform names `package`, when it has it.
    fn package(&self, package: Package) -> Option<PackageSpec>;

    /// How to read and change a setting that only this platform has.
    fn setting<'a>(&self, setting: &'a Setting) -> ModuleResult<Box<dyn Kind + 'a>> {
        Err(format!("{} does not exist on {}", setting.describe(), self.name()).into())
    }

    /// Whether a change that only this platform makes is already undone.
    fn already_undone(&self, _ctx: &Context, _change: &Change) -> ModuleResult<bool> {
        Ok(false)
    }

    /// Undoes a change that only this platform makes.
    fn undo(&self, _ctx: &Context, change: &Change) -> ModuleResult {
        Err(format!("{} cannot be undone on {}", change.describe(), self.name()).into())
    }
}

/// Arch, on a desktop or in WSL.
pub struct Arch;

impl Platform for Arch {
    fn name(&self) -> &'static str {
        "Arch"
    }

    fn packages(&self) -> &'static dyn PackageManager {
        &Pacman
    }

    fn package(&self, package: Package) -> Option<PackageSpec> {
        resolve_package(package, package_catalog::ARCH)
    }
}

pub struct Ubuntu;

impl Platform for Ubuntu {
    fn name(&self) -> &'static str {
        "Ubuntu"
    }

    fn packages(&self) -> &'static dyn PackageManager {
        &Apt
    }

    fn package(&self, package: Package) -> Option<PackageSpec> {
        resolve_package(package, package_catalog::UBUNTU)
    }
}
