//! `inayos-before-update`: names the unread Arch news that announces a manual step, so an
//! update that needs one never starts unannounced. It marks nothing read. A pacman hook runs
//! it before each upgrade, and the login notification runs it with `--titles`.
use std::process::ExitCode;

use clap::Parser;
use inayos_news_core::{Item, date, unread};

/// Prints the unread Arch news that announces a manual step. It never fails, so pacman goes
/// on with the upgrade.
#[derive(Parser)]
struct Arguments {
    /// Prints only the titles, one per line, and fails when the news cannot be read, so the
    /// caller can try again.
    #[arg(long)]
    titles: bool,
}

/// The lines pacman shows before the upgrade: nothing without `manual` items.
fn announcement(manual: &[Item]) -> String {
    if manual.is_empty() {
        return String::new();
    }
    let mut text = String::from("Unread Arch news announces a manual step for this update:\n");
    for item in manual {
        text.push_str(&format!(
            "  {}  {}\n    {}\n",
            date(item.published),
            item.title,
            item.link
        ));
    }
    text.push_str("Run inayos-news to read it and mark it read.\n");
    text
}

/// The items that announce a manual step.
fn manual(items: Vec<Item>) -> Vec<Item> {
    items
        .into_iter()
        .filter(Item::announces_manual_step)
        .collect()
}

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    match unread().map(manual) {
        Ok(items) if arguments.titles => {
            for item in items {
                println!("{}", item.title);
            }
        }
        Ok(items) => print!("{}", announcement(&items)),
        Err(error) if arguments.titles => {
            eprintln!("inayos-before-update: could not read the Arch news ({error})");
            return ExitCode::FAILURE;
        }
        Err(error) => println!("inayos-before-update: could not read the Arch news ({error})"),
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str, published: i64) -> Item {
        Item {
            title: title.to_owned(),
            link: format!("https://archlinux.org/news/{published}/"),
            published,
            body: String::new(),
        }
    }

    #[test]
    fn it_names_only_the_items_with_a_manual_step() {
        let valkey = item("Valkey to replace Redis", 1);
        let firmware = item("linux-firmware requires manual intervention", 86_400);
        assert_eq!(
            announcement(&manual(vec![item("Valkey to replace Redis", 1)])),
            ""
        );
        assert_eq!(
            announcement(&manual(vec![valkey, firmware])),
            "Unread Arch news announces a manual step for this update:\n  \
             1970-01-02  linux-firmware requires manual intervention\n    \
             https://archlinux.org/news/86400/\n\
             Run inayos-news to read it and mark it read.\n"
        );
    }
}
