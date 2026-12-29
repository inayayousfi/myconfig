//! The modules screen: a checkbox per optional module, grouped by what it is for, with a
//! sentence that says what it brings. The modules that every InayOS has do not show, nor do
//! those that the boot screen chooses. Unticking a module unticks the modules that need it;
//! ticking one ticks the modules it needs.
use iced::{
    Element, Length, Task, padding,
    widget::{Column, Id, button, checkbox, column, container, operation, scrollable, text},
};
use inayos_install_core::modules::{
    self, BATTERY_MODULE, ENCRYPTION_MODULE, KERNEL_MODULE, ModuleEntry, SECURE_BOOT_MODULE,
};

use super::{Key, Reply, list};
use inayos_theme as theme;

const MODULES: &str = "modules";

/// What a group of modules is for, in the order of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Games,
    Laptop,
    Development,
    Tools,
}

const GROUPS: [Group; 4] = [
    Group::Games,
    Group::Laptop,
    Group::Development,
    Group::Tools,
];

impl Group {
    fn title(self) -> &'static str {
        match self {
            Group::Games => "Games",
            Group::Laptop => "Laptop",
            Group::Development => "Development",
            Group::Tools => "Tools",
        }
    }
}

/// How the screen names a module and what the module brings.
struct Description {
    name: &'static str,
    group: Group,
    title: &'static str,
    brings: &'static str,
}

const fn describe(
    name: &'static str,
    group: Group,
    title: &'static str,
    brings: &'static str,
) -> Description {
    Description {
        name,
        group,
        title,
        brings,
    }
}

/// The optional modules, in the order of the screen. One that is missing here shows last,
/// under its own name.
const DESCRIPTIONS: &[Description] = &[
    describe(
        "games",
        Group::Games,
        "Game launchers",
        "Steam, Epic Games, Heroic for GOG, and Lutris, with Proton for Windows games.",
    ),
    describe(
        BATTERY_MODULE,
        Group::Laptop,
        "Battery care",
        "Stops charging at 80 % so the battery lasts more years, warns when it runs low, and \
         powers off cleanly before it is empty.",
    ),
    describe(
        "runtimes",
        Group::Development,
        "Programming languages",
        "Language runtimes and build tools.",
    ),
    describe(
        "neovim",
        Group::Development,
        "Neovim",
        "The code editor of the terminal, ready to use.",
    ),
    describe(
        "docker",
        Group::Development,
        "Docker",
        "Runs containers without administrator rights.",
    ),
    describe(
        "cli",
        Group::Development,
        "Command-line tools",
        "Search, Git and GitHub from the terminal.",
    ),
    describe(
        "zsh",
        Group::Development,
        "Zsh",
        "A terminal shell with suggestions and colors.",
    ),
    describe(
        "terminal-tools",
        Group::Development,
        "Yazi",
        "A file manager for the terminal, with previews.",
    ),
    describe(
        "herdr-core",
        Group::Development,
        "Herdr server",
        "Keeps terminals and coding agents running in the background.",
    ),
    describe(
        "herdr",
        Group::Development,
        "Herdr",
        "The window that shows those terminals and agents.",
    ),
    describe("helium", Group::Tools, "Helium", "The web browser."),
    describe(
        "cursor",
        Group::Tools,
        "Bibata pointer",
        "A black mouse pointer with rounded corners.",
    ),
    describe(
        "media",
        Group::Tools,
        "Videos, music and pictures",
        "VLC and the Loupe picture viewer.",
    ),
    describe(
        "printing",
        Group::Tools,
        "Printing",
        "Finds printers and prints to them.",
    ),
    describe(
        "math",
        Group::Tools,
        "Mathematics and PDF",
        "LaTeX, a calculator, Lean, and the Okular PDF reader.",
    ),
    describe(
        "android-phone",
        Group::Tools,
        "Android phone",
        "Controls an Android phone from this computer.",
    ),
    describe(
        "tailscale",
        Group::Tools,
        "Tailscale",
        "Joins your computers into one private network.",
    ),
    describe(
        "flatpak",
        Group::Tools,
        "Flatpak",
        "Installs applications from Flathub.",
    ),
    describe(
        "appimage",
        Group::Tools,
        "AppImage",
        "Runs applications that come as one file.",
    ),
    describe(
        "maintenance",
        Group::Tools,
        "Maintenance",
        "Tells you when an update needs you, and keeps downloads fast.",
    ),
    describe(
        "boot-rescue",
        Group::Tools,
        "Rescue screen",
        "Brings the login screen back when it dies, or opens Claude Code to repair the computer.",
    ),
    describe(
        "wake-sources",
        Group::Tools,
        "Quiet sleep",
        "Only the keyboard, the power button and the lid wake the computer.",
    ),
    describe(
        "login",
        Group::Tools,
        "Account logins",
        "Offers to log in to GitHub and Tailscale.",
    ),
    describe(
        "environment-inventory",
        Group::Tools,
        "Computer notes for agents",
        "A file that tells coding agents what this computer has.",
    ),
];

/// One row of the screen: a module that the user can leave out.
struct Row {
    /// Its place in the profile.
    entry: usize,
    group: Group,
    title: String,
    brings: &'static str,
}

/// The rows, in the order of the screen.
fn rows(entries: &[ModuleEntry], battery: bool) -> Vec<Row> {
    let chosen_elsewhere = [SECURE_BOOT_MODULE, ENCRYPTION_MODULE, KERNEL_MODULE];
    let place = |entry: &ModuleEntry| {
        DESCRIPTIONS
            .iter()
            .position(|description| description.name == entry.name)
            .unwrap_or(DESCRIPTIONS.len())
    };
    let mut shown: Vec<usize> = (0..entries.len())
        .filter(|index| {
            let entry = &entries[*index];
            !entry.locked
                && !chosen_elsewhere.contains(&entry.name.as_str())
                && (battery || entry.name != BATTERY_MODULE)
        })
        .collect();
    shown.sort_by_key(|index| place(&entries[*index]));
    shown
        .into_iter()
        .map(|entry| match DESCRIPTIONS.get(place(&entries[entry])) {
            Some(description) => Row {
                entry,
                group: description.group,
                title: description.title.to_owned(),
                brings: description.brings,
            },
            None => Row {
                entry,
                group: Group::Tools,
                title: entries[entry].name.clone(),
                brings: "",
            },
        })
        .collect()
}

pub struct State {
    entries: Result<Vec<ModuleEntry>, String>,
    /// Whether each module of the profile is ticked.
    ticked: Vec<bool>,
    rows: Vec<Row>,
    /// The row Up, Down and Space act on.
    highlight: Option<usize>,
    /// What the last tick or untick changed besides the module itself.
    note: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Message {
    /// A click on a row of the screen.
    Toggle(usize),
}

impl State {
    /// Every module starts ticked, except the battery module on a machine without `battery`.
    pub fn new(entries: Result<Vec<ModuleEntry>, String>, battery: bool) -> Self {
        let all = entries.as_deref().unwrap_or_default();
        let rows = rows(all, battery);
        State {
            ticked: all
                .iter()
                .map(|entry| battery || entry.name != BATTERY_MODULE)
                .collect(),
            highlight: (!rows.is_empty()).then_some(0),
            rows,
            entries,
            note: None,
        }
    }

    /// The name that the screen gives a module.
    fn shown_name(&self, name: &str) -> String {
        DESCRIPTIONS
            .iter()
            .find(|description| description.name == name)
            .map_or(name, |description| description.title)
            .to_owned()
    }

    pub fn ready(&self) -> bool {
        self.entries.is_ok()
    }

    /// The profile modules not to install, in profile order.
    pub fn skip(&self) -> Vec<String> {
        let Ok(entries) = &self.entries else {
            return Vec::new();
        };
        entries
            .iter()
            .zip(&self.ticked)
            .filter(|(_, ticked)| !**ticked)
            .map(|(entry, _)| entry.name.clone())
            .collect()
    }

    fn toggle(&mut self, row: usize) {
        let Some(index) = self.rows.get(row).map(|row| row.entry) else {
            return;
        };
        let Ok(entries) = &self.entries else {
            return;
        };
        let Some(entry) = entries.get(index) else {
            return;
        };
        let tick = !self.ticked[index];
        let linked = if tick {
            modules::requirements(entries, &entry.name)
        } else {
            modules::dependents(entries, &entry.name)
        };
        let mut changed = Vec::new();
        self.ticked[index] = tick;
        for name in linked {
            if let Some(at) = entries.iter().position(|other| other.name == name)
                && self.ticked[at] != tick
                && !entries[at].locked
            {
                self.ticked[at] = tick;
                changed.push(self.shown_name(&name));
            }
        }
        let name = self.shown_name(&entry.name);
        self.note = (!changed.is_empty()).then(|| {
            if tick {
                format!(
                    "{} needs {}, so they are ticked too.",
                    name,
                    changed.join(", ")
                )
            } else {
                format!(
                    "{} needs {}, so they are unticked too.",
                    changed.join(", "),
                    name
                )
            }
        });
    }

    pub fn update(&mut self, message: Message) -> Reply<Message> {
        let Message::Toggle(index) = message;
        self.highlight = Some(index);
        self.toggle(index);
        Reply::none()
    }

    pub fn key(&mut self, key: Key) -> Reply<Message> {
        let count = self.rows.len();
        match key {
            Key::Up | Key::Down => {
                let by = if key == Key::Up { -1 } else { 1 };
                match list::moved(self.highlight, count, by) {
                    Some(index) => {
                        self.highlight = Some(index);
                        Reply::task(reveal(index, count))
                    }
                    None => Reply::none(),
                }
            }
            Key::Space => {
                if let Some(index) = self.highlight {
                    self.toggle(index);
                }
                Reply::none()
            }
            Key::Next | Key::Previous => Reply::none(),
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        if let Err(reason) = &self.entries {
            return text(format!("The modules cannot be read: {reason}"))
                .color(theme::DANGER)
                .into();
        }
        let mut page = Column::new().spacing(4).padding([0, 12]);
        for group in GROUPS {
            let mut members = self
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| row.group == group)
                .peekable();
            if members.peek().is_none() {
                continue;
            }
            page = page.push(
                container(text(group.title()).size(theme::TEXT + 4).color(theme::PINK))
                    .padding([12, 0]),
            );
            for (index, row) in members {
                page = page.push(self.row(index, row));
            }
        }
        let mut screen = column![
            text(
                "Untick what you do not want. The desktop and what InayOS needs to work are \
                 always installed."
            )
            .color(theme::DIM),
        ]
        .spacing(12);
        if let Some(note) = &self.note {
            screen = screen.push(text(note).color(theme::PINK));
        }
        screen
            .push(scrollable(page).id(Id::new(MODULES)).height(Length::Fill))
            .into()
    }

    fn row<'a>(&self, index: usize, row: &'a Row) -> Element<'a, Message> {
        let highlighted = self.highlight == Some(index);
        let tick = checkbox(self.ticked[row.entry])
            .label(row.title.as_str())
            .size(26)
            .text_size(theme::TEXT)
            .width(Length::Fill)
            .on_toggle(move |_| Message::Toggle(index));
        let mut lines = column![tick].spacing(4);
        if !row.brings.is_empty() {
            // Under the title, past the box.
            lines = lines
                .push(container(text(row.brings).color(theme::DIM)).padding(padding::left(34)));
        }
        button(lines)
            .width(Length::Fill)
            .padding([12, theme::PAD])
            .style(move |theme, status| {
                let mut style = inayos_theme::row(false, false)(theme, status);
                if highlighted {
                    style.border.color = inayos_theme::PINK;
                    style.border.width = 3.0;
                }
                style
            })
            .on_press(Message::Toggle(index))
            .into()
    }
}

/// Scrolls so that row `index` of `count` shows. The rows differ in height, so the place is
/// a share of the whole list.
fn reveal(index: usize, count: usize) -> Task<Message> {
    let y = index as f32 / count.saturating_sub(1).max(1) as f32;
    operation::snap_to(Id::new(MODULES), operation::RelativeOffset { x: 0.0, y })
}

#[cfg(test)]
mod tests {
    use inayos_install_core::modules::ModuleEntry;

    use super::{Key, Message, State};

    fn entry(name: &str, needs: &[&str], locked: bool) -> ModuleEntry {
        ModuleEntry {
            name: name.into(),
            hard_needs: needs.iter().map(|need| (*need).into()).collect(),
            locked,
        }
    }

    fn profile() -> Vec<ModuleEntry> {
        vec![
            entry("base", &[], true),
            entry("runtimes", &["base"], false),
            entry("herdr-core", &["base", "runtimes"], false),
            entry("herdr", &["herdr-core"], false),
            entry("battery", &["base"], false),
            entry("secure-boot", &["base"], false),
            entry("games", &["base"], false),
        ]
    }

    /// The row that shows the module `name`.
    fn row(state: &State, name: &str) -> usize {
        let entries = state.entries.as_ref().unwrap();
        state
            .rows
            .iter()
            .position(|row| entries[row.entry].name == name)
            .unwrap()
    }

    fn toggle(state: &mut State, name: &str) {
        let row = row(state, name);
        state.update(Message::Toggle(row));
    }

    #[test]
    fn unticking_a_module_unticks_every_module_that_needs_it() {
        let mut state = State::new(Ok(profile()), true);
        toggle(&mut state, "runtimes");
        assert_eq!(state.skip(), ["runtimes", "herdr-core", "herdr"]);
    }

    #[test]
    fn ticking_a_module_again_ticks_the_modules_it_needs() {
        let mut state = State::new(Ok(profile()), true);
        toggle(&mut state, "runtimes");
        toggle(&mut state, "herdr");
        assert!(state.skip().is_empty());
    }

    #[test]
    fn only_the_modules_that_the_user_can_leave_out_show_by_use() {
        let state = State::new(Ok(profile()), true);
        let entries = state.entries.as_ref().unwrap();
        let shown: Vec<_> = state
            .rows
            .iter()
            .map(|row| entries[row.entry].name.as_str())
            .collect();
        assert_eq!(
            shown,
            ["games", "battery", "runtimes", "herdr-core", "herdr"]
        );
    }

    #[test]
    fn a_machine_without_a_battery_gets_no_battery_module_and_no_row_for_it() {
        let mut state = State::new(Ok(profile()), false);
        assert_eq!(state.skip(), ["battery"]);
        // The second row is then the first one after the games.
        state.key(Key::Down);
        state.key(Key::Space);
        assert!(state.skip().contains(&"runtimes".to_owned()));
    }
}
