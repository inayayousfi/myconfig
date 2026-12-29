//! The Arch news feed and which of its items the person has read. `inayos-news` shows them,
//! and `inayos-before-update` names those that announce a manual step.
//!
//! The feed comes through `curl`, which every Arch system has because pacman needs it.
mod feed;

use std::{fs, path::Path, process::Command};

pub use feed::{Item, date};

/// The Arch news feed.
const DEFAULT_URL: &str = "https://archlinux.org/feeds/news/";
/// Overrides the feed address, before the configuration file.
const URL_VARIABLE: &str = "INAYOS_NEWS_URL";
/// `url=<address>` there overrides the feed address.
const CONFIG: &str = "/etc/inayos-news.conf";
/// The publication time of the newest item read, in seconds since 1970 UTC. Its folder
/// belongs to root and the wheel group, so the user can mark the news read.
const READ_FOLDER: &str = "/var/lib/inayos-news";
pub const READ: &str = "/var/lib/inayos-news/read";
/// How long the feed may take, in seconds.
const TIMEOUT: &str = "10";

/// The items published after the newest one read, oldest first.
pub fn unread() -> Result<Vec<Item>, String> {
    let mut items = feed::parse(&fetch(&feed_url())?)?;
    feed::keep_unread(&mut items, read_mark());
    Ok(items)
}

/// The address of the feed: the environment variable, else the configuration file, else
/// the Arch feed.
fn feed_url() -> String {
    if let Ok(url) = std::env::var(URL_VARIABLE)
        && !url.trim().is_empty()
    {
        return url.trim().to_owned();
    }
    fs::read_to_string(CONFIG)
        .ok()
        .and_then(|text| configured_url(&text))
        .unwrap_or_else(|| DEFAULT_URL.to_owned())
}

/// The `url=` value of the configuration text. Lines that start with `#` are comments.
fn configured_url(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == "url" && !value.trim().is_empty()).then(|| value.trim().to_owned())
        })
}

fn fetch(url: &str) -> Result<String, String> {
    let output = Command::new("curl")
        .args([
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--max-time",
            TIMEOUT,
            url,
        ])
        .output()
        .map_err(|error| format!("could not start curl: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{url}: {}", stderr.trim()));
    }
    String::from_utf8(output.stdout).map_err(|_| format!("{url} is not UTF-8 text"))
}

/// The read mark. Without one, every item is unread.
fn read_mark() -> i64 {
    fs::read_to_string(READ)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
}

/// Marks every item up to `published` read.
/// It replaces the mark in one step, so a reader never sees half of it.
pub fn mark_read(published: i64) -> std::io::Result<()> {
    let temporary = Path::new(READ_FOLDER).join("read.new");
    fs::write(&temporary, format!("{published}\n"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&temporary, fs::Permissions::from_mode(0o664))?;
    }
    fs::rename(&temporary, READ)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_configuration_file_names_the_feed() {
        assert_eq!(
            configured_url("# The feed\nurl = http://10.0.2.2:8080/news.xml\n").as_deref(),
            Some("http://10.0.2.2:8080/news.xml")
        );
        assert_eq!(configured_url("#url=http://example.org\n"), None);
        assert_eq!(configured_url("url=\n"), None);
    }
}
