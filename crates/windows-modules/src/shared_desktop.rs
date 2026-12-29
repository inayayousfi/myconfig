//! Moves the items on the shared Public and Default desktops onto your own desktop.
//!
//! Writing to the shared desktops needs administrator rights, so a non-elevated run
//! starts `inayos-windows-shared-desktop` elevated. The
//! questions are asked before that step, so they go through `ctx.confirm` either way.
use std::{
    fs,
    path::{Path, PathBuf},
};

use inayos_modules::{
    Context, Footprint, Module, ModuleResult, Need, Unanswered,
    state::{Change, Previous},
};
use inayos_shared_desktop::{Moved, move_items, shared_desktops, shared_items, user_desktop};
use inayos_system::{is_administrator, powershell_quote, temporary_path};

pub struct SharedDesktop;

const ELEVATED_MOVE: &str = "move";
const ELEVATED_MOVE_BACK: &str = "move-back";

/// Runs `inayos-windows-shared-desktop <step>`, which stands beside this program, elevated with `paths`, and waits.
fn run_elevated(ctx: &Context, step: &str, paths: &[&Path]) -> ModuleResult {
    let mut script = format!(
        "& {} {}",
        powershell_quote(
            &std::env::current_exe()?
                .with_file_name("inayos-windows-shared-desktop.exe")
                .to_string_lossy()
        ),
        powershell_quote(step)
    );
    for path in paths {
        script.push(' ');
        script.push_str(&powershell_quote(&path.to_string_lossy()));
    }
    script.push_str("; exit $LASTEXITCODE");
    inayos_system::run_elevated(ctx, &script)
}

/// Asks whether each shared item may replace the item of the same name on `desktop`.
/// Returns the shared items the person agreed to, and the first question nobody answered.
fn ask_replacements(
    ctx: &Context,
    desktop: &Path,
) -> ModuleResult<(Vec<PathBuf>, Option<Unanswered>)> {
    let mut replace = Vec::new();
    let mut unanswered = None;
    for (from, to) in shared_items(desktop)? {
        if fs::symlink_metadata(&to).is_err() {
            continue;
        }
        let question = format!(
            "The shared desktop item {} would replace {}. Replace it?",
            from.display(),
            to.display()
        );
        match ctx.confirm(&question) {
            Ok(true) => replace.push(from),
            Ok(false) => {}
            Err(error) => {
                unanswered.get_or_insert(error);
            }
        }
    }
    Ok((replace, unanswered))
}

pub(crate) fn move_back(
    ctx: &Context,
    from: &Path,
    to: &Path,
    replaced: &Previous,
) -> ModuleResult {
    if is_administrator(ctx)? {
        return inayos_shared_desktop::move_back(from, to, replaced);
    }
    let file = temporary_path("shared-desktop-undo");
    let change = Moved {
        from: from.to_path_buf(),
        to: to.to_path_buf(),
        replaced: replaced.clone(),
    };
    fs::write(&file, serde_json::to_vec(&change)?)?;
    let result = run_elevated(ctx, ELEVATED_MOVE_BACK, &[&file]);
    let _ = fs::remove_file(&file);
    result
}

fn change(Moved { from, to, replaced }: Moved) -> Change {
    Change::Moved { from, to, replaced }
}

/// Moves the shared items onto `desktop`, here when this run is elevated and otherwise
/// through the elevated step, and records each move.
fn move_all(ctx: &Context, desktop: &Path, replace: &[PathBuf]) -> ModuleResult {
    if is_administrator(ctx)? {
        return move_items(desktop, replace, &mut |moved| ctx.record(change(moved)));
    }
    let file = temporary_path("shared-desktop");
    let replace_file = temporary_path("shared-desktop-replace");
    fs::write(&replace_file, serde_json::to_vec(replace)?)?;
    let result =
        run_elevated(ctx, ELEVATED_MOVE, &[&file, desktop, &replace_file]).map_err(|error| {
            format!("the elevated step did not finish ({error}); untick shared-desktop to skip it")
        });
    let _ = fs::remove_file(&replace_file);
    // Record the moves the elevated step made, even when it stopped partway.
    let recorded = fs::read(&file)
        .ok()
        .map(|contents| serde_json::from_slice::<Vec<Moved>>(&contents))
        .transpose()?
        .unwrap_or_default();
    let _ = fs::remove_file(&file);
    for moved in recorded {
        ctx.record(change(moved))?;
    }
    Ok(result?)
}

impl Module for SharedDesktop {
    fn name(&self) -> &'static str {
        "shared-desktop"
    }

    fn needs(&self) -> &'static [Need] {
        &[]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint::default()
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        if !cfg!(windows) {
            return Err("the shared desktop exists only on Windows".into());
        }
        let desktop = user_desktop(ctx)?;
        let (replace, unanswered) = ask_replacements(ctx, &desktop)?;
        move_all(ctx, &desktop, &replace)?;
        // The items nobody answered for stay, and the next install asks again.
        match unanswered {
            Some(unanswered) => Err(unanswered.into()),
            None => Ok(()),
        }
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        let desktop = user_desktop(ctx)?;
        for source in shared_desktops()?.iter().filter(|source| source.is_dir()) {
            for entry in fs::read_dir(source)? {
                let name = entry?.file_name();
                // An item you chose to keep blocks the shared one with the same name.
                if !name.to_string_lossy().eq_ignore_ascii_case("desktop.ini")
                    && fs::symlink_metadata(desktop.join(&name)).is_err()
                {
                    return Err(format!(
                        "{} is still on a shared desktop",
                        source.join(name).display()
                    )
                    .into());
                }
            }
        }
        Ok(())
    }

    fn remove(&self, _ctx: &Context) -> ModuleResult {
        Ok(())
    }
}
