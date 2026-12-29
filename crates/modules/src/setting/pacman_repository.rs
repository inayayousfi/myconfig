//! A repository of Arch's mirrors in `/etc/pacman.conf`, such as `multilib`. Arch ships it
//! commented out, and pacman reads it once its section is there.
use std::path::Path;

use super::{Kind, PRESENT};
use crate::{
    Context, ModuleResult,
    support::{install_system_file, read_system_file},
};

const PACMAN_CONF: &str = "/etc/pacman.conf";
const MIRRORS: &str = "Include = /etc/pacman.d/mirrorlist";

pub(super) struct PacmanRepository<'a> {
    pub name: &'a str,
}

fn config(ctx: &Context) -> ModuleResult<String> {
    Ok(read_system_file(ctx, PACMAN_CONF)?.ok_or_else(|| format!("{PACMAN_CONF} is missing"))?)
}

fn replace(ctx: &Context, contents: &str) -> ModuleResult {
    install_system_file(ctx, Path::new(PACMAN_CONF), contents.as_bytes(), "0644")
}

fn enabled(conf: &str, name: &str) -> bool {
    let header = format!("[{name}]");
    conf.lines().any(|line| line.trim() == header)
}

/// `conf` with the repository on: its commented section where Arch ships it, or a new
/// section at the end.
fn with_repository(conf: &str, name: &str) -> String {
    if enabled(conf, name) {
        return conf.to_owned();
    }
    let commented = format!("#[{name}]\n#{MIRRORS}\n");
    let section = format!("[{name}]\n{MIRRORS}\n");
    if conf.contains(&commented) {
        return conf.replacen(&commented, &section, 1);
    }
    let separator = if conf.ends_with('\n') { "\n" } else { "\n\n" };
    format!("{conf}{separator}{section}")
}

/// `conf` with the repository's section commented out, line by line.
fn without_repository(conf: &str, name: &str) -> String {
    let header = format!("[{name}]");
    let mut inside = false;
    conf.split_inclusive('\n')
        .map(|line| {
            let text = line.trim();
            if text.starts_with('[') {
                inside = text == header;
            }
            if inside && !text.is_empty() && !text.starts_with('#') {
                format!("#{line}")
            } else {
                line.to_owned()
            }
        })
        .collect()
}

impl Kind for PacmanRepository<'_> {
    fn describe(&self) -> String {
        format!("pacman repository {}", self.name)
    }

    fn presence(&self) -> bool {
        true
    }

    fn read(&self, ctx: &Context) -> ModuleResult<Option<String>> {
        Ok(enabled(&config(ctx)?, self.name).then(|| PRESENT.to_owned()))
    }

    fn write(&self, ctx: &Context, _value: &str) -> ModuleResult {
        replace(ctx, &with_repository(&config(ctx)?, self.name))
    }

    fn delete(&self, ctx: &Context) -> ModuleResult {
        replace(ctx, &without_repository(&config(ctx)?, self.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The end of the `pacman.conf` that Arch's pacman package ships.
    const SHIPPED: &str = "\
[extra]
Include = /etc/pacman.d/mirrorlist

#[multilib-testing]
#Include = /etc/pacman.d/mirrorlist

#[multilib]
#Include = /etc/pacman.d/mirrorlist

# An example of a custom package repository.
#[custom]
#SigLevel = Optional TrustAll
";

    #[test]
    fn multilib_goes_on_where_arch_ships_it_and_off_again() {
        let on = with_repository(SHIPPED, "multilib");
        assert_eq!(
            on,
            SHIPPED.replace(
                "#[multilib]\n#Include = /etc/pacman.d/mirrorlist",
                "[multilib]\nInclude = /etc/pacman.d/mirrorlist"
            )
        );
        assert_eq!(with_repository(&on, "multilib"), on);
        assert_eq!(without_repository(&on, "multilib"), SHIPPED);
    }

    #[test]
    fn a_configuration_without_the_section_gets_one_after_the_others() {
        let conf = "[core]\nInclude = /etc/pacman.d/mirrorlist";
        let on = with_repository(conf, "multilib");
        assert_eq!(
            on,
            format!("{conf}\n\n[multilib]\nInclude = /etc/pacman.d/mirrorlist\n")
        );
        assert!(!enabled(&without_repository(&on, "multilib"), "multilib"));
        assert!(enabled(&without_repository(&on, "multilib"), "core"));
    }
}
