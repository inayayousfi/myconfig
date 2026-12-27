//! Whether a screen that a person can use is up: a login screen or a desktop on seat0. The
//! rescue console does not count, because a system that needs it did not start well.
use crate::system::System;

/// The value of `key` in `loginctl`'s `key=value` lines.
fn property<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
}

fn loginctl(system: &dyn System, args: &[&str]) -> Option<String> {
    let output = system.run("loginctl", args).ok()?;
    output.success().then_some(output.stdout)
}

pub fn is_up(system: &dyn System) -> bool {
    let Some(seat) = loginctl(system, &["show-seat", "seat0", "--property=Sessions"]) else {
        return false;
    };
    property(&seat, "Sessions")
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|session| loginctl(system, &["show-session", session]))
        .any(|session| {
            matches!(property(&session, "Type"), Some("wayland" | "x11"))
                && property(&session, "State") != Some("closing")
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeSystem, ok};

    #[test]
    fn a_login_screen_is_a_screen_and_a_rescue_console_is_not() {
        let system = FakeSystem::default();
        assert!(!is_up(&system));
        system.respond(
            "loginctl show-seat seat0 --property=Sessions",
            ok("Sessions=3 1\n"),
        );
        system.respond(
            "loginctl show-session 3",
            ok("Id=3\nType=tty\nClass=user\nState=active\n"),
        );
        system.respond(
            "loginctl show-session 1",
            ok("Id=1\nType=wayland\nClass=greeter\nState=closing\n"),
        );
        assert!(!is_up(&system));
        system.respond(
            "loginctl show-session 1",
            ok("Id=1\nType=wayland\nClass=greeter\nState=active\n"),
        );
        assert!(is_up(&system));
    }
}
