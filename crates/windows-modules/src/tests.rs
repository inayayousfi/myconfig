//! The Windows modules against fake Windows programs in a temporary home.
use std::fs;

use inayos_modules::{
    Module, runner,
    state::{Action, Change},
    testing::{Answers, Sandbox, incomplete},
};

/// Fake PowerShells where Defender keeps its allowed apps in a file, and only an elevated
/// pwsh changes them. With `refused`, the person refuses every administrator prompt.
fn defender(sandbox: &Sandbox, refused: bool) {
    let elevate = if refused { "exit 1" } else { ":" };
    sandbox.fake(
        "pwsh.exe",
        &format!(
            r#"allowed="$INAYOS_TEST_ROOT/allowed"
case "$3" in
    '$PROFILE') printf '%s\n' "$HOME/Documents/PowerShell/Microsoft.PowerShell_profile.ps1" ;;
    *Get-MpPreference*) if [ -e "$allowed" ]; then echo allowed; else echo blocked; fi ;;
    *-Verb\ RunAs*)
        printf 'defender %s\n' "$INAYOS_ELEVATED_SCRIPT" >> "$INAYOS_TEST_LOG"; {elevate}
        case "$INAYOS_ELEVATED_SCRIPT" in
            *Add-MpPreference*) : > "$allowed" ;;
            *Remove-MpPreference*) rm -f "$allowed" ;;
        esac ;;
esac"#
        ),
    );
    sandbox.fake(
        "powershell.exe",
        r#"printf '%s\n' "$HOME/Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1""#,
    );
}

#[test]
fn a_refused_administrator_prompt_leaves_nothing_for_remove_to_ask_again() {
    let sandbox = Sandbox::for_system("powershell-profile-refused", &crate::Windows);
    defender(&sandbox, true);
    let modules: [&dyn Module; 1] = [&crate::PowerShellProfile];
    let io = Answers::new(None);
    let report = incomplete(sandbox.with(&io, |ctx| runner::install(ctx, &modules, &modules)));
    assert_eq!(report.failed.len(), 1);
    sandbox
        .with(&io, |ctx| runner::remove(ctx, &modules, &modules, false))
        .unwrap();
    assert_eq!(
        sandbox.calls("Remove-MpPreference"),
        0,
        "remove showed an administrator prompt for an entry that was never added"
    );
}

#[test]
fn the_powershell_profile_allows_the_installer_through_controlled_folder_access_until_removed() {
    let sandbox = Sandbox::for_system("powershell-profile", &crate::Windows);
    defender(&sandbox, false);
    let io = Answers::new(None);
    sandbox
        .with(&io, |ctx| {
            runner::install(
                ctx,
                &[&crate::PowerShellProfile],
                &[&crate::PowerShellProfile],
            )
        })
        .unwrap();
    assert!(sandbox.root.join("allowed").exists());
    // The installer itself writes the profile, so it is the program Defender must allow.
    let installer = std::env::current_exe().unwrap();
    assert_eq!(
        sandbox.calls(&format!(
            "Add-MpPreference -ControlledFolderAccessAllowedApplications '{}'",
            installer.display()
        )),
        1
    );

    sandbox
        .with(&io, |ctx| {
            runner::remove(
                ctx,
                &[&crate::PowerShellProfile],
                &[&crate::PowerShellProfile],
                false,
            )
        })
        .unwrap();
    assert!(!sandbox.root.join("allowed").exists());
    assert_eq!(
        sandbox.calls(&format!(
            "Remove-MpPreference -ControlledFolderAccessAllowedApplications '{}'",
            installer.display()
        )),
        1
    );
    assert!(!sandbox.home.join("Documents").exists());
}

#[test]
fn remove_unregisters_the_arch_distribution_once_whatever_its_records_say() {
    let sandbox = Sandbox::for_system("arch-wsl-remove", &crate::Windows);
    sandbox.fake(
        "wsl.exe",
        r#"registered="$INAYOS_TEST_ROOT/distributions"
case "$1" in
    --list) cat "$registered" ;;
    --unregister) printf 'wsl %s\n' "$*" >> "$INAYOS_TEST_LOG"
        grep -Fxq "$2" "$registered" || exit 1
        grep -Fxv "$2" "$registered" > "$registered.new"; mv "$registered.new" "$registered" ;;
esac"#,
    );
    fs::write(
        sandbox.root.join("distributions"),
        "Ubuntu\nhost-subsystem\n",
    )
    .unwrap();
    // Two installs that each recorded the distribution, as installs did before the record
    // was kept to one.
    let io = Answers::new(Some(true));
    for _ in 0..2 {
        sandbox.with(&io, |ctx| {
            ctx.state().borrow_mut().begin(Action::Install).unwrap();
            ctx.set_module(crate::ArchWsl::NAME);
            ctx.record(Change::WslDistribution {
                name: "host-subsystem".to_owned(),
            })
            .unwrap();
        });
    }
    let modules: [&dyn Module; 1] = [&crate::ArchWsl];
    sandbox
        .with(&io, |ctx| runner::remove(ctx, &modules, &modules, false))
        .unwrap();
    assert_eq!(sandbox.calls("wsl --unregister host-subsystem"), 1);
    assert_eq!(
        fs::read_to_string(sandbox.root.join("distributions")).unwrap(),
        "Ubuntu\n"
    );
    assert!(
        sandbox.with(&io, |ctx| !runner::installed(ctx, &crate::ArchWsl)),
        "the record of the distribution that was already gone still blocks remove"
    );
}
