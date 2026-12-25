//! The InayOS Media Tray, which routes PipeWire playback, as a user service.
use xshell::cmd;

use crate::{
    Context, Footprint, Module, ModuleResult, Need, Package, ServiceScope,
    deploy::verify_package,
    support::{require_executable, require_programs, verify_packages},
};

pub struct Pipewire;

const PACKAGES: &[Package] = &[Package::Python, Package::Pyside6];
const SERVICE: &str = "inayos-media-tray.service";

impl Module for Pipewire {
    fn name(&self) -> &'static str {
        "pipewire"
    }

    fn needs(&self) -> &'static [Need] {
        &[Need::Hard("base")]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint {
            packages: PACKAGES.to_vec(),
            settings: Vec::new(),
        }
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        let sh = ctx.shell;
        ctx.install_packages(PACKAGES)?;
        require_programs(
            ctx,
            &[
                "python",
                "systemctl",
                "pactl",
                "pacat",
                "pw-dump",
                "pw-metadata",
            ],
        )?;
        ctx.deploy_config("pipewire")?;
        let tray = ctx.home.join(".local/bin/inayos-media-tray");
        require_executable(&tray)?;
        ctx.run(cmd!(sh, "python -m py_compile {tray}"))?;
        // The tray writes the chosen outputs and their modes there.
        let choices = ctx.home.join(".local/state/inayos/media-tray.json");
        if !choices.exists() && !ctx.was_created(&choices) {
            ctx.created(&choices, false)?;
        }
        ctx.enable_service(SERVICE, ServiceScope::User)?;
        ctx.reload_user_manager()?;
        if ctx.graphical_session()? {
            ctx.restart_service(SERVICE, ServiceScope::User).map(drop)
        } else {
            ctx.stop_service(SERVICE, ServiceScope::User)
        }
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        let sh = ctx.shell;
        verify_packages(ctx, PACKAGES)?;
        verify_package(ctx, "pipewire")?;
        let tray = ctx.home.join(".local/bin/inayos-media-tray");
        require_executable(&tray)?;
        ctx.run(cmd!(sh, "python -m py_compile {tray}"))?;
        ctx.run(cmd!(sh, "systemctl --user --quiet is-enabled {SERVICE}"))
    }

    fn remove(&self, _ctx: &Context) -> ModuleResult {
        Ok(())
    }
}
