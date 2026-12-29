//! The boot screen: three cards, of which one is chosen, and the Secure Boot switch. The
//! signed kernel and encryption exclude each other, so one card covers both.
use iced::{
    Border, Element, Length,
    widget::{button, column, container, scrollable, text, toggler},
};
use inayos_install_core::{Boot, BootChoice};

use super::{Key, Reply};
use inayos_theme as theme;

/// The cards, in the order of the screen.
const CARDS: [BootChoice; 3] = [
    BootChoice::Gaming,
    BootChoice::Encrypted,
    BootChoice::Classic,
];

pub struct State {
    tpm2: bool,
    /// Whether the firmware is in Setup Mode, or why that could not be read.
    setup_mode: Result<bool, String>,
    /// Whether the disk answer erases the whole disk, which encryption needs.
    whole_disk: bool,
    choice: BootChoice,
    secure_boot: bool,
    /// What Space acts on.
    outlined: Item,
}

/// One thing of the screen that Space acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Card(BootChoice),
    SecureBoot,
}

#[derive(Clone, Debug)]
pub enum Message {
    Choice(BootChoice),
    SecureBoot(bool),
}

pub fn label(choice: BootChoice) -> &'static str {
    match choice {
        BootChoice::Gaming => "Gaming",
        BootChoice::Encrypted => "Encrypted",
        BootChoice::Classic => "Classic",
    }
}

fn explanation(choice: BootChoice) -> &'static str {
    match choice {
        BootChoice::Gaming => {
            "Made for games, including online games with an anti-cheat such as Fortnite. The \
             computer can sleep, but not hibernate. The disk is not encrypted."
        }
        BootChoice::Encrypted => {
            "Nobody can read your files if the computer is stolen. It opens the disk by itself \
             when it starts, without a password. The end of the install shows a recovery key to \
             keep. It can hibernate. Online games with a strict anti-cheat do not run."
        }
        BootChoice::Classic => {
            "The computer can hibernate, and the disk is not encrypted. Online games with a \
             strict anti-cheat do not run."
        }
    }
}

impl State {
    /// Starts on the gaming card, or on the classic one without the TPM 2.0 that an
    /// anti-cheat needs. Secure Boot starts on where the firmware can take the keys.
    pub fn new(tpm2: bool, setup_mode: Result<bool, String>) -> Self {
        let choice = if tpm2 {
            BootChoice::Gaming
        } else {
            BootChoice::Classic
        };
        State {
            tpm2,
            secure_boot: setup_mode == Ok(true),
            setup_mode,
            whole_disk: true,
            choice,
            outlined: Item::Card(choice),
        }
    }

    /// Takes the disk answer. The encrypted card gives way to the first one when the disk is
    /// no longer erased.
    pub fn set_whole_disk(&mut self, whole_disk: bool) {
        self.whole_disk = whole_disk;
        if self.unavailable(self.choice).is_some() {
            self.choice = BootChoice::Gaming;
            self.outlined = Item::Card(self.choice);
        }
    }

    /// Why `choice` cannot be chosen, or None.
    fn unavailable(&self, choice: BootChoice) -> Option<&'static str> {
        match choice {
            BootChoice::Encrypted if !self.tpm2 => {
                Some("Not available: this computer has no TPM 2.0, the chip that opens the disk.")
            }
            BootChoice::Encrypted if !self.whole_disk => Some(
                "Not available: it needs the choice that erases the whole disk, on the screen \
                 before.",
            ),
            _ => None,
        }
    }

    fn secure_boot_available(&self) -> bool {
        self.setup_mode == Ok(true)
    }

    /// What Up and Down go through.
    fn items(&self) -> Vec<Item> {
        CARDS
            .into_iter()
            .filter(|choice| self.unavailable(*choice).is_none())
            .map(Item::Card)
            .chain(self.secure_boot_available().then_some(Item::SecureBoot))
            .collect()
    }

    pub fn update(&mut self, message: Message) {
        match message {
            Message::Choice(choice) if self.unavailable(choice).is_none() => {
                self.outlined = Item::Card(choice);
                self.choice = choice;
            }
            Message::Choice(_) => {}
            Message::SecureBoot(on) => {
                self.outlined = Item::SecureBoot;
                self.secure_boot = on && self.secure_boot_available();
            }
        }
    }

    /// Up and Down outline another item, and Space chooses the card or turns the switch.
    pub fn key(&mut self, key: Key) -> Reply<Message> {
        let by = match key {
            Key::Up => -1,
            Key::Down => 1,
            Key::Space => {
                self.update(match self.outlined {
                    Item::Card(choice) => Message::Choice(choice),
                    Item::SecureBoot => Message::SecureBoot(!self.secure_boot),
                });
                return Reply::none();
            }
            Key::Next | Key::Previous => return Reply::none(),
        };
        let items = self.items();
        let at = items.iter().position(|item| *item == self.outlined);
        if let Some(index) = super::list::moved(at, items.len(), by) {
            self.outlined = items[index];
        }
        Reply::none()
    }

    pub fn answer(&self) -> Boot {
        Boot {
            choice: self.choice,
            secure_boot: self.secure_boot,
        }
    }

    fn card(&self, choice: BootChoice) -> Element<'_, Message> {
        let reason = self.unavailable(choice);
        let selected = self.choice == choice;
        let outlined = self.outlined == Item::Card(choice);
        let mut lines = column![text(label(choice)).size(theme::TEXT + 6)].spacing(6);
        lines = lines.push(text(explanation(choice)));
        if let Some(reason) = reason {
            lines = lines.push(text(reason));
        }
        button(lines)
            .width(Length::Fill)
            .padding(theme::PAD)
            .style(move |theme, status| {
                let mut style = theme::row(selected, false)(theme, status);
                style.border = outline(outlined, if selected { theme::WHITE } else { theme::PINK });
                style
            })
            .on_press_maybe(reason.is_none().then_some(Message::Choice(choice)))
            .into()
    }

    /// What the Secure Boot switch does, and what stays to do when it cannot be turned on.
    fn secure_boot_explanation(&self) -> String {
        let gaming = self.choice == BootChoice::Gaming;
        match &self.setup_mode {
            Ok(true) if gaming && !self.secure_boot => {
                "Online games with an anti-cheat do not start without it.".to_owned()
            }
            Ok(true) => {
                "The computer starts only systems it knows. Windows keeps starting.".to_owned()
            }
            Ok(false) if gaming => {
                "It cannot be turned on now, because the firmware is not in Setup Mode. InayOS \
                 installs anyway, and only online games with an anti-cheat wait for it: later, \
                 turn on Setup Mode in the firmware settings, then run: inayos-setup install secure-boot"
                    .to_owned()
            }
            Ok(false) => {
                "It cannot be turned on now, because the firmware is not in Setup Mode.".to_owned()
            }
            Err(reason) => {
                format!("Whether the firmware is in Setup Mode could not be read: {reason}.")
            }
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let outlined = self.outlined == Item::SecureBoot;
        let secure_boot = container(
            column![
                toggler(self.secure_boot)
                    .label("Secure Boot")
                    .on_toggle_maybe(self.secure_boot_available().then_some(Message::SecureBoot))
                    .size(32)
                    .text_size(theme::TEXT + 2)
                    .style(theme::toggler),
                text(self.secure_boot_explanation()).color(theme::DIM),
            ]
            .spacing(8),
        )
        .padding(theme::PAD)
        .width(Length::Fill)
        .style(move |_| container::Style {
            border: outline(outlined, theme::PINK),
            ..container::Style::default()
        });
        let mut page = column![].spacing(12);
        for choice in CARDS {
            page = page.push(self.card(choice));
        }
        page = page
            .push(secure_boot)
            .push(text("Click a card, or use Up, Down and Space.").color(theme::DIM));
        // The page scrolls, so a small screen or the on-screen keyboard hides nothing for
        // good.
        scrollable(page).height(Length::Fill).into()
    }
}

/// The border of an item, drawn only on the outlined one. Its width never changes, so nothing
/// moves when the outline does.
fn outline(outlined: bool, color: iced::Color) -> Border {
    Border {
        color: if outlined {
            color
        } else {
            iced::Color::TRANSPARENT
        },
        width: 3.0,
        radius: 8.0.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_machine_starts_on_gaming_with_a_tpm_and_on_classic_without_one() {
        assert_eq!(
            State::new(true, Ok(false)).answer().choice,
            BootChoice::Gaming
        );
        assert_eq!(
            State::new(false, Ok(false)).answer().choice,
            BootChoice::Classic
        );
    }

    #[test]
    fn encryption_needs_a_tpm_and_a_disk_that_is_erased() {
        let mut without_tpm = State::new(false, Ok(false));
        without_tpm.update(Message::Choice(BootChoice::Encrypted));
        assert_eq!(without_tpm.answer().choice, BootChoice::Classic);

        let mut state = State::new(true, Ok(false));
        state.key(Key::Down);
        state.key(Key::Space);
        assert_eq!(state.answer().choice, BootChoice::Encrypted);
        state.set_whole_disk(false);
        assert_eq!(state.answer().choice, BootChoice::Gaming);
        // Down now goes past the encrypted card.
        state.key(Key::Down);
        state.key(Key::Space);
        assert_eq!(state.answer().choice, BootChoice::Classic);
    }

    #[test]
    fn secure_boot_turns_on_only_while_the_firmware_is_in_setup_mode() {
        let mut ready = State::new(true, Ok(true));
        assert!(ready.answer().secure_boot);
        ready.update(Message::SecureBoot(false));
        assert!(!ready.answer().secure_boot);

        for setup_mode in [Ok(false), Err("efivarfs is missing".to_owned())] {
            let mut locked = State::new(true, setup_mode);
            locked.update(Message::SecureBoot(true));
            assert!(!locked.answer().secure_boot);
        }
    }
}
