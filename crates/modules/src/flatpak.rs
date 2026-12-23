//! Flatpak with the Flathub remote.
use xshell::cmd;

use crate::{
    Context, Footprint, Module, ModuleResult, Need, Package, Setting, Update,
    support::verify_packages,
};

pub struct Flatpak;

/// The Flathub description that Arch's flatpak package ships. Adding the remote from it needs no
/// network, so an outage of dl.flathub.org does not fail the install.
const FLATHUB_FILE: &str = "/usr/share/flatpak/remotes.d/flathub.flatpakrepo";

fn flathub() -> Setting {
    Setting::FlatpakRemote {
        name: "flathub".to_owned(),
        from: FLATHUB_FILE.to_owned(),
    }
}

impl Module for Flatpak {
    fn name(&self) -> &'static str {
        "flatpak"
    }

    fn needs(&self) -> &'static [Need] {
        &[Need::Hard("base")]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint {
            packages: vec![Package::Flatpak],
            settings: vec![flathub()],
        }
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        ctx.install_packages(&[Package::Flatpak])?;
        ctx.add(flathub())
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        verify_packages(ctx, &[Package::Flatpak])?;
        if flathub().read(ctx)?.is_none() {
            return Err("the Flathub remote is missing".into());
        }
        Ok(())
    }

    fn remove(&self, _ctx: &Context) -> ModuleResult {
        Ok(())
    }

    fn updates(&self, ctx: &Context) -> ModuleResult<Vec<Update>> {
        if ctx.find_program("flatpak").is_err() {
            return Ok(Vec::new());
        }
        Ok(vec![Update {
            name: "Flatpak apps",
            run: |ctx| {
                ctx.run_in_terminal(cmd!(ctx.shell, "flatpak update -y"))?;
                ctx.run_in_terminal(cmd!(ctx.shell, "flatpak uninstall --unused -y"))
            },
        }])
    }
}
