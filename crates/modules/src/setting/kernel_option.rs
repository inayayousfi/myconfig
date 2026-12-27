//! An option in `/etc/kernel/cmdline`, whose value is what follows `=`, or empty for an
//! option without one. The first option written creates the file with the options that mount
//! the root, and deleting the last one deletes it.
use std::path::Path;

use xshell::cmd;

use super::Kind;
use crate::{
    Context, ModuleResult,
    boot_config::{KERNEL_CMDLINE, option_in, root_cmdline, with_option, without_option},
    support::{install_system_file, read_system_file},
};

pub(super) struct KernelOption<'a> {
    pub name: &'a str,
}

fn replace(ctx: &Context, contents: &str) -> ModuleResult {
    let path = Path::new(KERNEL_CMDLINE);
    let folder = path.parent().ok_or("the kernel options have no folder")?;
    ctx.run(cmd!(ctx.shell, "sudo mkdir -p {folder}"))?;
    install_system_file(ctx, path, contents.as_bytes(), "0644")
}

impl Kind for KernelOption<'_> {
    fn describe(&self) -> String {
        format!("kernel option {}", self.name)
    }

    fn read(&self, ctx: &Context) -> ModuleResult<Option<String>> {
        let cmdline = read_system_file(ctx, KERNEL_CMDLINE)?.unwrap_or_default();
        Ok(option_in(&cmdline, self.name))
    }

    fn write(&self, ctx: &Context, value: &str) -> ModuleResult {
        let cmdline = match read_system_file(ctx, KERNEL_CMDLINE)? {
            Some(cmdline) => cmdline,
            None => root_cmdline(ctx)?,
        };
        replace(ctx, &with_option(&cmdline, self.name, value))
    }

    fn delete(&self, ctx: &Context) -> ModuleResult {
        let Some(cmdline) = read_system_file(ctx, KERNEL_CMDLINE)? else {
            return Ok(());
        };
        let left = without_option(&cmdline, self.name);
        // Without a root that `root_cmdline` can name, the InayOS installer wrote the file.
        if root_cmdline(ctx).is_ok_and(|root| root == left) {
            return ctx.run(cmd!(ctx.shell, "sudo rm -f -- {KERNEL_CMDLINE}"));
        }
        replace(ctx, &left)
    }
}
