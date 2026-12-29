//! The keys of package repositories in pacman's keyring.
use std::{fs, path::Path};

use xshell::cmd;

use crate::{Context, ModuleResult, support::with_temporary_directory};

/// Deletes each key it is given that pacman's keyring holds, so it also succeeds when the
/// keys are already gone.
const DELETE_KEYS: &str = r#"for key; do sudo pacman-key --list-keys "$key" >/dev/null 2>&1 || continue; sudo pacman-key --delete "$key" || exit 1; done"#;

/// Whether pacman's keyring lacks one of `keys`, given as fingerprints.
pub(crate) fn keys_missing(ctx: &Context, keys: &[String]) -> ModuleResult<bool> {
    for key in keys {
        if !ctx.succeeds(cmd!(ctx.shell, "sudo pacman-key --list-keys {key}"))? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Records the undo that deletes `keys` from pacman's keyring, before they are added.
pub(crate) fn record_key_removal(ctx: &Context, keys: &[String]) -> ModuleResult {
    let mut args = vec!["-c", DELETE_KEYS, "sh"];
    args.extend(keys.iter().map(String::as_str));
    ctx.record_undo_command(Path::new("/bin/sh"), &args)
}

/// Adds the key file `key` to pacman's keyring and trusts `fingerprints`, unless the
/// keyring already holds them.
pub(crate) fn trust_key(ctx: &Context, key: &[u8], fingerprints: &[String]) -> ModuleResult {
    if !keys_missing(ctx, fingerprints)? {
        return Ok(());
    }
    record_key_removal(ctx, fingerprints)?;
    with_temporary_directory("pacman-key", |folder| {
        let file = folder.join("key.gpg");
        fs::write(&file, key)?;
        ctx.run(cmd!(ctx.shell, "sudo pacman-key --add {file}"))?;
        for fingerprint in fingerprints {
            ctx.run(cmd!(ctx.shell, "sudo pacman-key --lsign-key {fingerprint}"))?;
        }
        Ok(())
    })
}
