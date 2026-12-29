//! `inayos-news`: shows every unread Arch news item, then marks them read.
use std::process::ExitCode;

use clap::Parser;
use inayos_news_core::{READ, date, mark_read, unread};

/// Prints every unread Arch news item with its text, then marks them read.
#[derive(Parser)]
struct Arguments;

fn main() -> ExitCode {
    Arguments::parse();
    let unread = match unread() {
        Ok(unread) => unread,
        Err(error) => {
            eprintln!("error: could not read the Arch news: {error}");
            return ExitCode::FAILURE;
        }
    };
    let Some(newest) = unread.iter().map(|item| item.published).max() else {
        println!("No unread Arch news.");
        return ExitCode::SUCCESS;
    };
    for item in &unread {
        let mark = if item.announces_manual_step() {
            "  [manual step]"
        } else {
            ""
        };
        println!(
            "{}  {}{mark}\n{}\n\n{}\n",
            date(item.published),
            item.title,
            item.link,
            item.body
        );
    }
    if let Err(error) = mark_read(newest) {
        eprintln!(
            "error: could not mark the news read in {READ}: {error}. The folder belongs to root \
             and the wheel group."
        );
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
