//! What a module receives: commands, questions, and recorded changes.
use std::{
    cell::{Cell, RefCell},
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use inayos_system::remove_user_path;
use inayos_system::{Interaction, RunMode, System};
use inayos_utils::PackageSpec;
use package_catalog::Package;
use serde::{Deserialize, Serialize};
use xshell::{Shell, cmd};

use crate::{
    ModuleResult, Platform, Setting,
    package_manager::PackageManager,
    state::{Change, Previous, StateStore},
};

/// Whether a service starts at boot or login, and whether it runs now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServiceState {
    pub enabled: bool,
    pub active: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceScope {
    System,
    User,
}

/// Whether a step that needs the running system happened now, or waits until the installed
/// system starts because the run is in installer mode.
#[must_use]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Applied {
    Now,
    Deferred,
}

pub struct Context<'a> {
    platform: &'static dyn Platform,
    system: System<'a>,
    state: &'a RefCell<StateStore>,
    module: Cell<&'static str>,
    retry_waits: &'static [Duration],
}

/// Running commands and talking to the person need no recorded state, so a module reaches
/// them through the system that its context works on.
impl<'a> std::ops::Deref for Context<'a> {
    type Target = System<'a>;

    fn deref(&self) -> &Self::Target {
        &self.system
    }
}

impl<'a> Context<'a> {
    pub fn new(
        platform: &'static dyn Platform,
        shell: &'a Shell,
        home: &'a Path,
        io: &'a dyn Interaction,
        state: &'a RefCell<StateStore>,
    ) -> Self {
        Self {
            platform,
            system: System::new(shell, home, io),
            state,
            module: Cell::new(""),
            retry_waits: &[],
        }
    }

    /// The same context with a failed module install tried again after each of `waits`.
    #[must_use]
    pub fn with_retry_waits(mut self, waits: &'static [Duration]) -> Self {
        self.retry_waits = waits;
        self
    }

    /// The waits before each new try of a failed module install. A run tries only once
    /// unless its interface sets them.
    pub(crate) fn retry_waits(&self) -> &'static [Duration] {
        self.retry_waits
    }

    /// The same context for a run in `mode`.
    #[must_use]
    pub fn with_run_mode(mut self, mode: RunMode) -> Self {
        self.system = self.system.with_run_mode(mode);
        self
    }

    /// The system that this run sets up.
    pub fn platform(&self) -> &'static dyn Platform {
        self.platform
    }

    pub fn set_module(&self, module: &'static str) {
        self.module.set(module);
    }

    /// The changes of the current module that its last removal did not undo, oldest first.
    pub(crate) fn pending(&self) -> Vec<crate::state::Pending> {
        self.state.borrow().pending(self.module.get())
    }

    pub fn state(&self) -> &RefCell<StateStore> {
        self.state
    }

    // Recorded changes.

    pub fn record(&self, change: Change) -> ModuleResult {
        let mut state = self.state.borrow_mut();
        if state.recorded_in_run(self.module.get(), &change) {
            return Ok(());
        }
        state.record(self.module.get(), change)
    }

    pub fn specs(&self, packages: &[Package]) -> ModuleResult<Vec<(Package, PackageSpec)>> {
        packages
            .iter()
            .map(|package| {
                self.platform
                    .package(*package)
                    .map(|spec| (*package, spec))
                    .ok_or_else(|| {
                        format!(
                            "no package mapping for {package:?} on {}",
                            self.platform.name()
                        )
                        .into()
                    })
            })
            .collect()
    }

    /// How this run's package system names `package`.
    pub fn spec(&self, package: Package) -> ModuleResult<PackageSpec> {
        Ok(self.specs(&[package])?[0].1)
    }

    /// The package system this run installs with.
    pub fn packages(&self) -> &'static dyn PackageManager {
        self.platform.packages()
    }

    /// Installs the missing packages and records each one before installing it, so
    /// `remove` uninstalls only those.
    pub fn install_packages(&self, packages: &[Package]) -> ModuleResult {
        let manager = self.packages();
        let mut missing = Vec::new();
        let mut targets = Vec::new();
        for (package, spec) in self.specs(packages)? {
            let installed = manager.installed(self, spec)?;
            if !installed {
                self.record(Change::PackageInstalled(package))?;
                missing.push(spec);
            }
            if !installed || manager.moves_installed(spec) {
                targets.push(spec);
            }
        }
        if targets.is_empty() {
            return Ok(());
        }
        manager.install(self, &targets)?;
        for spec in missing {
            if !manager.installed(self, spec)? {
                manager.still_missing(self, spec)?;
            }
        }
        Ok(())
    }

    /// Installs the pacman packages that `names` lists, which the module found at run time
    /// outside the package catalog, and records each missing one before installing it, so
    /// `remove` can uninstall it.
    pub fn install_named_packages(&self, names: &[String]) -> ModuleResult {
        self.install_named_packages_from(None, names)
    }

    /// `install_named_packages`, from one pacman repository when several hold the packages.
    pub fn install_named_packages_from(
        &self,
        repository: Option<&str>,
        names: &[String],
    ) -> ModuleResult {
        let manager = self.packages();
        let mut missing = Vec::new();
        for name in names {
            let spec = named_spec(name);
            if !manager.installed(self, spec)? {
                self.record(Change::NamedPackageInstalled { name: name.clone() })?;
                missing.push(spec);
            }
        }
        if missing.is_empty() {
            return Ok(());
        }
        let targets: Vec<PackageSpec> = missing
            .iter()
            .map(|spec| match repository {
                Some(repository) => named_spec(&format!("{repository}/{}", spec.name)),
                None => *spec,
            })
            .collect();
        manager.install(self, &targets)?;
        for spec in missing {
            if !manager.installed(self, spec)? {
                manager.still_missing(self, spec)?;
            }
        }
        Ok(())
    }

    /// Uninstalls the installed packages and records each one before uninstalling it, so
    /// `remove` can reinstall them.
    pub fn uninstall_packages(&self, packages: &[Package]) -> ModuleResult {
        let manager = self.packages();
        let mut installed = Vec::new();
        for (package, spec) in self.specs(packages)? {
            if manager.installed(self, spec)? {
                self.record(Change::PackageUninstalled(package))?;
                installed.push(spec);
            }
        }
        if installed.is_empty() {
            return Ok(());
        }
        manager.uninstall(self, &installed)
    }

    /// Changes a setting after recording its current value, or records around the call
    /// each key that its KDE tool changes. A setting that only exists or not goes through
    /// `add` instead.
    pub fn set(&self, setting: Setting, value: &str) -> ModuleResult {
        if setting.presence() {
            return Err(format!("{} has no value to set; add it", setting.describe()).into());
        }
        self.change(setting, value)
    }

    /// Adds a setting that only exists or not, after recording that it was missing.
    pub fn add(&self, setting: Setting) -> ModuleResult {
        if !setting.presence() {
            return Err(format!("{} needs a value", setting.describe()).into());
        }
        self.change(setting, crate::setting::PRESENT)
    }

    fn change(&self, setting: Setting, value: &str) -> ModuleResult {
        let previous = setting.read(self)?;
        let unchanged = previous.as_deref() == Some(value);
        if unchanged && !setting.reapplies() {
            return Ok(());
        }
        let files = setting.kde_files();
        if !files.is_empty() {
            return self.write_recording_kde_keys(&setting, value, files);
        }
        if !unchanged {
            self.record(Change::Setting {
                setting: setting.clone(),
                previous,
            })?;
        }
        setting.write(self, value)
    }

    /// Writes a setting whose KDE tool changes more keys than the value, then records each
    /// key it changed in `files` with the value from before, also when the tool fails part
    /// way. This is the one recording that follows the change: which keys the tool changes is
    /// known only afterwards. `remove` then puts back only those keys, so keys that the
    /// person or another module writes in the same files later stay.
    fn write_recording_kde_keys(
        &self,
        setting: &Setting,
        value: &str,
        files: &[&str],
    ) -> ModuleResult {
        let before = files
            .iter()
            .map(|file| crate::setting::kde_entries(self, file))
            .collect::<ModuleResult<Vec<_>>>()?;
        let written = setting.write(self, value);
        // Every changed key is recorded even when one record fails, so remove can still put
        // back the others; the first failure is reported after the loop.
        let mut recorded = Ok(());
        for (file, before) in files.iter().zip(&before) {
            let after = crate::setting::kde_entries(self, file)?;
            for (setting, previous) in crate::setting::kde_changes(file, before, &after) {
                let result = self.record(Change::Setting { setting, previous });
                if recorded.is_ok() {
                    recorded = result;
                }
            }
        }
        written.and(recorded)
    }

    /// Deletes a setting after recording its current value.
    pub fn unset(&self, setting: Setting) -> ModuleResult {
        let Some(previous) = setting.read(self)? else {
            return Ok(());
        };
        self.record(Change::Setting {
            setting: setting.clone(),
            previous: Some(previous),
        })?;
        setting.delete(self)
    }

    /// Records a setting that a program is about to change by itself.
    pub fn record_setting(&self, setting: Setting) -> ModuleResult {
        let previous = setting.read(self)?;
        self.record(Change::Setting { setting, previous })
    }

    /// Records a setting that a program already changed, with the value it had before.
    pub fn record_setting_previous(
        &self,
        setting: Setting,
        previous: Option<String>,
    ) -> ModuleResult {
        self.record(Change::Setting { setting, previous })
    }

    /// Creates the missing parent directories of `path` and records each one.
    fn create_parents(&self, path: &Path) -> ModuleResult {
        let Some(parent) = path.parent() else {
            return Ok(());
        };
        let mut missing = Vec::new();
        let mut current = Some(parent);
        while let Some(directory) = current {
            if fs::symlink_metadata(directory).is_ok() {
                break;
            }
            missing.push(directory.to_path_buf());
            current = directory.parent();
        }
        for directory in missing.into_iter().rev() {
            fs::create_dir(&directory)?;
            self.record(Change::CreatedDirectory {
                path: directory,
                system: false,
            })?;
        }
        Ok(())
    }

    /// Writes a file owned by the user after recording what was there.
    pub fn write_file(&self, path: &Path, contents: &[u8], executable: bool) -> ModuleResult {
        let previous = Previous::capture(path)?;
        match &previous {
            Previous::File {
                contents: current,
                executable: current_executable,
            } if Previous::contents(current)? == contents && *current_executable == executable => {
                return Ok(());
            }
            Previous::Directory { .. } => {
                return Err(
                    format!("expected a file, found a directory: {}", path.display()).into(),
                );
            }
            _ => {}
        }
        self.create_parents(path)?;
        self.record(Change::File {
            path: path.to_path_buf(),
            system: false,
            previous: previous.clone(),
        })?;
        if matches!(previous, Previous::Link { .. }) {
            fs::remove_file(path)?;
        }
        fs::write(path, contents)?;
        crate::state::set_executable(path, executable)?;
        if fs::read(path)? != contents {
            return Err(format!("written file differs: {}", path.display()).into());
        }
        Ok(())
    }

    /// Points `path` at `target` after recording what was there.
    pub fn link(&self, path: &Path, target: &Path) -> ModuleResult {
        if fs::read_link(path).is_ok_and(|current| current == target) {
            return Ok(());
        }
        let previous = Previous::capture(path)?;
        self.create_parents(path)?;
        self.record(Change::File {
            path: path.to_path_buf(),
            system: false,
            previous: previous.clone(),
        })?;
        remove_user_path(path)?;
        crate::state::symlink(target, path)
    }

    /// Deletes a path owned by the user after recording it.
    pub fn delete(&self, path: &Path) -> ModuleResult {
        let previous = Previous::capture(path)?;
        if previous == Previous::Missing {
            return Ok(());
        }
        self.record(Change::File {
            path: path.to_path_buf(),
            system: false,
            previous,
        })?;
        remove_user_path(path)
    }

    /// Writes a root-owned file with `sudo install` after recording what was there.
    pub fn write_system_file(&self, path: &Path, contents: &[u8], mode: &str) -> ModuleResult {
        let sh = self.shell;
        let previous = if self.succeeds(cmd!(sh, "sudo test -e {path}"))? {
            if !self.succeeds(cmd!(sh, "sudo test -f {path}"))? {
                return Err(format!("expected a file: {}", path.display()).into());
            }
            let current = self.read_bytes(cmd!(sh, "sudo cat {path}"))?;
            if current == contents {
                return Ok(());
            }
            Previous::file(&current, false)
        } else {
            Previous::Missing
        };
        let mut missing = Vec::new();
        let mut current = path.parent();
        while let Some(directory) = current {
            if self.succeeds(cmd!(sh, "sudo test -d {directory}"))? {
                break;
            }
            missing.push(directory.to_path_buf());
            current = directory.parent();
        }
        for directory in missing.into_iter().rev() {
            self.run(cmd!(sh, "sudo install -d {directory}"))?;
            self.record(Change::CreatedDirectory {
                path: directory,
                system: true,
            })?;
        }
        self.record(Change::File {
            path: path.to_path_buf(),
            system: true,
            previous,
        })?;
        crate::support::install_system_file(self, path, contents, mode)
    }

    /// Records a root-owned file or link before a program changes it by itself, so
    /// `remove` puts it back.
    pub fn record_system_path(&self, path: &Path) -> ModuleResult {
        let sh = self.shell;
        let previous = if self.succeeds(cmd!(sh, "sudo test -L {path}"))? {
            Previous::Link {
                target: PathBuf::from(self.read(cmd!(sh, "sudo readlink {path}"))?),
            }
        } else if self.succeeds(cmd!(sh, "sudo test -f {path}"))? {
            Previous::file(&self.read_bytes(cmd!(sh, "sudo cat {path}"))?, false)
        } else if self.succeeds(cmd!(sh, "sudo test -e {path}"))? {
            return Err(format!("expected a file or a link: {}", path.display()).into());
        } else {
            Previous::Missing
        };
        self.record(Change::File {
            path: path.to_path_buf(),
            system: true,
            previous,
        })
    }

    /// Records a user file before a program changes it by itself.
    pub fn record_path(&self, path: &Path) -> ModuleResult {
        let mut missing = Vec::new();
        let mut current = path.parent();
        while let Some(directory) = current {
            if fs::symlink_metadata(directory).is_ok() {
                break;
            }
            missing.push(directory.to_path_buf());
            current = directory.parent();
        }
        for directory in missing.into_iter().rev() {
            self.record(Change::CreatedDirectory {
                path: directory,
                system: false,
            })?;
        }
        self.record(Change::File {
            path: path.to_path_buf(),
            system: false,
            previous: Previous::capture(path)?,
        })
    }

    /// Records a package built from this repository that was not installed before.
    pub(crate) fn local_package_installed(&self, name: &str) -> ModuleResult {
        self.record(Change::LocalPackage {
            name: name.to_owned(),
        })
    }

    /// Deletes a root-owned file after recording its contents.
    pub fn delete_system_file(&self, path: &Path) -> ModuleResult {
        let sh = self.shell;
        if !self.succeeds(cmd!(sh, "sudo test -e {path}"))? {
            return Ok(());
        }
        if !self.succeeds(cmd!(sh, "sudo test -f {path}"))? {
            return Err(format!("expected a file: {}", path.display()).into());
        }
        let current = self.read_bytes(cmd!(sh, "sudo cat {path}"))?;
        self.record(Change::File {
            path: path.to_path_buf(),
            system: true,
            previous: Previous::file(&current, false),
        })?;
        self.run(cmd!(sh, "sudo rm -f -- {path}"))
    }

    /// Records a folder that a program is about to create, which `remove` deletes only
    /// when it is empty, so files that others put in it later stay.
    pub fn created_directory(&self, path: &Path, system: bool) -> ModuleResult {
        self.record(Change::CreatedDirectory {
            path: path.to_path_buf(),
            system,
        })
    }

    /// Records a path that did not exist before this module created it.
    pub fn created(&self, path: &Path, system: bool) -> ModuleResult {
        self.record(Change::Created {
            path: path.to_path_buf(),
            system,
            ask: false,
        })
    }

    /// Whether this module recorded creating `path` in a run that was not removed yet.
    pub fn was_created(&self, path: &Path) -> bool {
        self.state
            .borrow()
            .pending(self.module.get())
            .iter()
            .any(|entry| matches!(&entry.change, Change::Created { path: created, .. } if created == path))
    }

    /// Records a created file that people or agents edit later, so `remove` asks first.
    pub fn created_user_data(&self, path: &Path) -> ModuleResult {
        self.record(Change::Created {
            path: path.to_path_buf(),
            system: false,
            ask: true,
        })
    }

    /// Enables a service so it starts at boot or login, without starting it.
    pub fn enable_service(&self, unit: &str, scope: ServiceScope) -> ModuleResult {
        if self.record_service(unit, scope)? {
            return Ok(());
        }
        let sh = self.shell;
        match scope {
            ServiceScope::System => self.run(cmd!(sh, "sudo systemctl enable {unit}")),
            ServiceScope::User => self.run(cmd!(sh, "systemctl --user enable {unit}")),
        }
    }

    /// Records the enabled state of a service that a program is about to enable by itself.
    /// Returns whether the service is already enabled, which leaves nothing to record.
    pub fn record_service(&self, unit: &str, scope: ServiceScope) -> ModuleResult<bool> {
        if self.service_enabled(unit, scope)? {
            return Ok(true);
        }
        self.record(Change::Service {
            unit: unit.to_owned(),
            scope,
            was_enabled: false,
        })?;
        Ok(false)
    }

    /// Whether a service starts at boot or login. `systemctl is-enabled` reads the unit
    /// links, so it answers in installer mode too.
    pub(crate) fn service_enabled(&self, unit: &str, scope: ServiceScope) -> ModuleResult<bool> {
        let user = scope_argument(scope);
        let (_, state) =
            self.read_unchecked(cmd!(self.shell, "systemctl {user...} is-enabled {unit}"))?;
        Ok(state == "enabled")
    }

    /// Whether a service runs now. Nothing runs in installer mode.
    pub fn service_active(&self, unit: &str, scope: ServiceScope) -> ModuleResult<bool> {
        if self.installer_mode() {
            return Ok(false);
        }
        let user = scope_argument(scope);
        self.succeeds(cmd!(
            self.shell,
            "systemctl {user...} --quiet is-active {unit}"
        ))
    }

    /// Whether a service is enabled, and whether it is active.
    pub fn service_state(&self, unit: &str, scope: ServiceScope) -> ModuleResult<ServiceState> {
        Ok(ServiceState {
            enabled: self.service_enabled(unit, scope)?,
            active: self.service_active(unit, scope)?,
        })
    }

    /// Fails unless a service runs now. In installer mode it fails unless the service is
    /// enabled, so it starts once the installed system does.
    pub fn require_active(&self, unit: &str, scope: ServiceScope) -> ModuleResult<Applied> {
        if self.installer_mode() {
            if !self.service_enabled(unit, scope)? {
                return Err(format!(
                    "{unit} is not enabled, so nothing starts it on the installed system"
                )
                .into());
            }
            return Ok(Applied::Deferred);
        }
        if !self.service_active(unit, scope)? {
            return Err(format!("{unit} is not active").into());
        }
        Ok(Applied::Now)
    }

    /// Starts a service and checks that it runs. Installer mode only checks that the
    /// service is enabled.
    pub fn start_service(&self, unit: &str, scope: ServiceScope) -> ModuleResult<Applied> {
        self.change_running(unit, scope, "start")
    }

    /// Restarts a service, so it reads its new configuration, and checks that it runs.
    /// Installer mode only checks that the service is enabled.
    pub fn restart_service(&self, unit: &str, scope: ServiceScope) -> ModuleResult<Applied> {
        self.change_running(unit, scope, "restart")
    }

    fn change_running(
        &self,
        unit: &str,
        scope: ServiceScope,
        action: &str,
    ) -> ModuleResult<Applied> {
        if self.installer_mode() {
            self.deferred(&format!("{action} {unit}"));
            return self.require_active(unit, scope);
        }
        let sh = self.shell;
        match scope {
            ServiceScope::System => self.run(cmd!(sh, "sudo systemctl {action} {unit}"))?,
            ServiceScope::User => self.run(cmd!(sh, "systemctl --user {action} {unit}"))?,
        }
        self.require_active(unit, scope)
    }

    /// Stops a running service. Nothing runs in installer mode, so there it does nothing.
    pub fn stop_service(&self, unit: &str, scope: ServiceScope) -> ModuleResult {
        if self.installer_mode() {
            return Ok(());
        }
        let sh = self.shell;
        match scope {
            ServiceScope::System => self.run(cmd!(sh, "sudo systemctl stop {unit}")),
            ServiceScope::User => self.run(cmd!(sh, "systemctl --user stop {unit}")),
        }
    }

    /// Makes the user's systemd manager read changed unit files. Installer mode has no
    /// running manager: the one that starts at the first login reads them anyway.
    pub fn reload_user_manager(&self) -> ModuleResult {
        if self.installer_mode() {
            self.deferred("systemctl --user daemon-reload");
            return Ok(());
        }
        self.run(cmd!(self.shell, "systemctl --user daemon-reload"))
    }

    /// Whether the user's systemd manager, which runs the user services, has `group` among
    /// its groups. A login made after the group was added has it, but a manager that
    /// started earlier keeps its old groups until every session of the user ends. In
    /// installer mode the manager starts at the first login, after this run, so it has
    /// every group the run added.
    pub fn user_manager_has_group(&self, group: &str) -> ModuleResult<bool> {
        if self.installer_mode() {
            return Ok(true);
        }
        let sh = self.shell;
        let manager = format!("user@{}.service", self.read(cmd!(sh, "id -u"))?);
        let pid = self.read(cmd!(
            sh,
            "systemctl show --property=MainPID --value {manager}"
        ))?;
        if pid.is_empty() || pid == "0" {
            return Ok(false);
        }
        let groups = self.read(cmd!(sh, "ps -o supgrp= -p {pid}"))?;
        Ok(groups.split(',').any(|member| member.trim() == group))
    }

    /// Whether a graphical session of the user runs now. None runs in installer mode.
    pub fn graphical_session(&self) -> ModuleResult<bool> {
        self.service_active("graphical-session.target", ServiceScope::User)
    }

    /// Whether systemd keeps `user`'s services running without a login. Installer mode
    /// has no running login manager, so it reads the file that the login manager keeps.
    pub fn lingering(&self, user: &str) -> ModuleResult<bool> {
        if self.installer_mode() {
            return Ok(Path::new("/var/lib/systemd/linger").join(user).exists());
        }
        let (_, linger) = self.read_unchecked(cmd!(
            self.shell,
            "loginctl show-user {user} -p Linger --value"
        ))?;
        Ok(linger == "yes")
    }

    /// Whether systemd runs the services this run enables: the running system's systemd,
    /// or in installer mode the installed system's, which always boots with it.
    pub fn systemd_manages_services(&self) -> bool {
        self.installer_mode() || Path::new("/run/systemd/system").is_dir()
    }

    /// Runs a step that acts on the running system rather than on files, such as loading
    /// a kernel module or asking the running desktop to reload. In installer mode the
    /// running system is the installer's own, so the step does not run: the installed
    /// system does the same from its files when it starts. `step` names it in the output.
    pub fn on_running_system(
        &self,
        step: &str,
        action: impl FnOnce() -> ModuleResult,
    ) -> ModuleResult<Applied> {
        if self.installer_mode() {
            self.deferred(step);
            return Ok(Applied::Deferred);
        }
        action()?;
        Ok(Applied::Now)
    }

    /// Runs a step that only the system an installer-mode run builds needs, because a
    /// running system already has that part from whoever installed it, such as its boot
    /// manager. On a running system the step does not run, and the module works with what
    /// the system has.
    pub fn on_new_system(&self, action: impl FnOnce() -> ModuleResult) -> ModuleResult {
        if self.installer_mode() {
            return action();
        }
        Ok(())
    }

    /// Reports that `missing`, a part of the system that a module builds on, was not
    /// found. A running system may lack it, so there the run notes that it skips `skipped`
    /// and the module goes on without it. The system an installer-mode run builds must
    /// have it, so there it fails.
    pub fn missing_part(&self, missing: &str, skipped: &str) -> ModuleResult {
        if self.installer_mode() {
            return Err(format!("{missing} was not found, which {skipped} needs").into());
        }
        self.note(&format!(
            "Skipping {skipped} because {missing} was not found"
        ));
        Ok(())
    }

    /// Disables and stops a service after recording whether it was enabled and active.
    pub fn disable_service(&self, unit: &str, scope: ServiceScope) -> ModuleResult {
        let before = self.service_state(unit, scope)?;
        self.disable_service_previous(unit, scope, before)
    }

    /// Disables and stops a service that a program, such as a package install, may have
    /// turned on by itself. `before` is its state from before that program ran. Only a
    /// service that was on before is recorded, so `remove` turns on only what was on.
    pub fn disable_service_previous(
        &self,
        unit: &str,
        scope: ServiceScope,
        before: ServiceState,
    ) -> ModuleResult {
        if before.enabled || before.active {
            self.record(Change::ServiceDisabled {
                unit: unit.to_owned(),
                scope,
                was_enabled: before.enabled,
                was_active: before.active,
            })?;
        }
        let now = self.service_state(unit, scope)?;
        if !now.enabled && !now.active {
            return Ok(());
        }
        // Nothing runs in installer mode, so there is nothing to stop.
        let stop: &[&str] = if self.installer_mode() {
            &[]
        } else {
            &["--now"]
        };
        let sh = self.shell;
        match scope {
            ServiceScope::System => self.run(cmd!(sh, "sudo systemctl disable {stop...} {unit}")),
            ServiceScope::User => self.run(cmd!(sh, "systemctl --user disable {stop...} {unit}")),
        }
    }

    /// Records the command that undoes what a program is about to change by itself.
    /// `remove` runs it with the other undos, newest first.
    pub fn record_undo_command(&self, program: &Path, args: &[&str]) -> ModuleResult {
        self.record(Change::UndoCommand {
            program: program.to_path_buf(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        })
    }

    /// Records that the person declined this module's install, so its `verify` passes.
    pub fn record_declined(&self) -> ModuleResult {
        if self.declined() {
            return Ok(());
        }
        self.record(Change::Declined)
    }

    /// Marks an earlier decline of this module undone, because the person accepted the install.
    pub fn record_accepted(&self) -> ModuleResult {
        let pending = self.state.borrow().pending(self.module.get());
        for entry in pending {
            if matches!(entry.change, Change::Declined) {
                self.record(Change::Undone {
                    snapshot: entry.snapshot,
                    index: entry.index,
                })?;
            }
        }
        Ok(())
    }

    /// Whether the person declined this module's install and has not accepted it since.
    pub fn declined(&self) -> bool {
        self.state
            .borrow()
            .pending(self.module.get())
            .iter()
            .any(|entry| matches!(entry.change, Change::Declined))
    }

    pub fn deploy_config(&self, package: &str) -> ModuleResult {
        crate::deploy::stow_package(self, package)
    }
}

pub(crate) fn scope_argument(scope: ServiceScope) -> Vec<&'static str> {
    match scope {
        ServiceScope::System => Vec::new(),
        ServiceScope::User => vec!["--user"],
    }
}

/// The pacman package `name`, which a module found at run time outside the package
/// catalog. A package specification holds a name for the whole run, so the name is kept
/// until the program ends; a run names a handful of such packages.
pub(crate) fn named_spec(name: &str) -> PackageSpec {
    PackageSpec {
        tool: inayos_utils::PackageTool::Pacman,
        name: Box::leak(name.to_owned().into_boxed_str()),
        apt_repository: None,
    }
}
