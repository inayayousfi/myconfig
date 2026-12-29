//! Claude Code's own state file, which InayOS programs read and change.
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use crate::SystemResult;

/// The first of the characters that stand in for half pairs. They are for private use, so
/// no text gives them a meaning.
const STAND_INS: u32 = 0x10_F000;

/// Where Claude keeps its state. `configured` is the value of `CLAUDE_CONFIG_DIR`, which
/// moves it.
pub fn state_file(home: &Path, configured: Option<OsString>) -> PathBuf {
    let configured = configured
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let legacy = configured
        .clone()
        .unwrap_or_else(|| home.join(".claude"))
        .join(".config.json");
    if legacy.exists() {
        return legacy;
    }
    configured
        .unwrap_or_else(|| home.to_owned())
        .join(".claude.json")
}

/// The JSON `text` with a stand-in for each half of a UTF-16 pair that is alone. JavaScript
/// writes such a half when it cuts a text inside an emoji, and Rust's texts cannot hold it.
pub fn without_half_pairs(text: &str) -> SystemResult<String> {
    let is_stand_in =
        |character: char| (STAND_INS..STAND_INS + 0x800).contains(&(character as u32));
    if text.contains(is_stand_in) {
        return Err("Claude's state holds characters that InayOS cannot keep".into());
    }
    let unit = |at: usize| {
        let digits = text.get(at..)?.strip_prefix("\\u")?.get(..4)?;
        u32::from_str_radix(digits, 16).ok()
    };
    let mut result = String::with_capacity(text.len());
    let mut rest = 0;
    while let Some(found) = text[rest..].find('\\') {
        let escape = rest + found;
        result.push_str(&text[rest..escape]);
        let (length, stand_in) = match unit(escape) {
            Some(0xD800..=0xDBFF) if matches!(unit(escape + 6), Some(0xDC00..=0xDFFF)) => {
                (12, None)
            }
            Some(half @ 0xD800..=0xDFFF) => (6, char::from_u32(STAND_INS + half - 0xD800)),
            Some(_) => (6, None),
            // The escaped character can take more than one byte only in a damaged file.
            None => (
                1 + text[escape + 1..].chars().next().map_or(0, char::len_utf8),
                None,
            ),
        };
        match stand_in {
            Some(character) => result.push(character),
            None => result.push_str(&text[escape..escape + length]),
        }
        rest = escape + length;
    }
    result.push_str(&text[rest..]);
    Ok(result)
}

/// The JSON `text` with the half pairs back in place of their stand-ins.
pub fn with_half_pairs(text: &str) -> String {
    text.chars()
        .map(
            |character| match (character as u32).checked_sub(STAND_INS) {
                Some(half @ 0..0x800) => format!("\\u{:04x}", 0xD800 + half),
                _ => character.to_string(),
            },
        )
        .collect()
}
