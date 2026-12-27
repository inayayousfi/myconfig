//! The window: one big card per system. A click on a card asks to confirm, and the second
//! click restarts.
use std::thread;

use iced::{
    Element, Length, Subscription, Task,
    futures::channel::oneshot,
    keyboard::{self, key::Named},
    widget::{Column, button, column, container, row, scrollable, text},
    window,
};
use inayos_theme as theme;

use crate::{
    machine,
    systems::{System, Target},
};

struct App {
    systems: Result<Vec<System>, String>,
    /// Whether the running system is the previous one.
    previous: bool,
    /// The system that waits for the confirmation.
    asked: Option<System>,
    restarting: bool,
    problem: Option<String>,
}

#[derive(Clone, Debug)]
enum Message {
    Ask(System),
    Cancel,
    Restart,
    Restarted(Result<(), String>),
}

impl App {
    fn new(systems: Result<Vec<System>, String>, previous: bool) -> Self {
        App {
            systems,
            previous,
            asked: None,
            restarting: false,
            problem: None,
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Ask(system) => {
                self.problem = None;
                self.asked = Some(system);
            }
            Message::Cancel if self.restarting => {}
            Message::Cancel if self.asked.is_none() => return iced::exit(),
            Message::Cancel => self.asked = None,
            Message::Restart if self.restarting => {}
            Message::Restart => {
                if let Some(system) = &self.asked {
                    self.restarting = true;
                    let target = system.target.clone();
                    let (sender, receiver) = oneshot::channel();
                    thread::spawn(move || {
                        let _ = sender.send(machine::restart_into(&target));
                    });
                    return Task::perform(receiver, |result| {
                        Message::Restarted(result.unwrap_or_else(|_| Err("it stopped".to_owned())))
                    });
                }
            }
            Message::Restarted(Ok(())) => return iced::exit(),
            Message::Restarted(Err(reason)) => {
                self.restarting = false;
                self.asked = None;
                self.problem = Some(format!("The computer could not restart: {reason}"));
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let page = match &self.asked {
            Some(system) => self.confirmation(system),
            None => self.choice(),
        };
        container(page)
            .padding(24)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn choice(&self) -> Element<'_, Message> {
        let mut page = column![title("Restart into")].spacing(16);
        if let Some(problem) = &self.problem {
            page = page.push(text(problem).color(theme::DANGER));
        }
        if self.previous {
            page = page.push(
                text("This is the previous InayOS. A normal restart goes back to the current one.")
                    .color(theme::DIM),
            );
        }
        match &self.systems {
            Err(reason) => page
                .push(text(format!("The systems cannot be read: {reason}")).color(theme::DANGER))
                .into(),
            Ok(systems) if systems.is_empty() => {
                page.push(text("This computer has no other system.")).into()
            }
            Ok(systems) => {
                let cards = systems.iter().map(card);
                page.push(
                    scrollable(Column::with_children(cards).spacing(12))
                        .spacing(12)
                        .height(Length::Fill),
                )
                .into()
            }
        }
    }

    fn confirmation<'a>(&self, system: &'a System) -> Element<'a, Message> {
        let restart = if self.restarting {
            "Restarting..."
        } else {
            "Restart now"
        };
        column![
            text(format!("Restart into {}", system.name))
                .size(theme::TITLE)
                .color(theme::PINK),
            text(explanation(&system.target)),
            row![
                big_button(restart)
                    .style(theme::primary)
                    .on_press_maybe((!self.restarting).then_some(Message::Restart)),
                big_button("Cancel")
                    .style(theme::secondary)
                    .on_press_maybe((!self.restarting).then_some(Message::Cancel)),
            ]
            .spacing(16),
        ]
        .spacing(24)
        .into()
    }

    fn subscription(&self) -> Subscription<Message> {
        keyboard::listen().filter_map(|event| match event {
            keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(Named::Escape),
                ..
            } => Some(Message::Cancel),
            _ => None,
        })
    }
}

fn title(label: &str) -> text::Text<'_, iced::Theme> {
    text(label).size(theme::TITLE).color(theme::PINK)
}

fn explanation(target: &Target) -> &'static str {
    match target {
        Target::Firmware(_) => {
            "The computer restarts into it once. The restart after that comes back to InayOS."
        }
        Target::Previous => {
            "InayOS as it was before the last update. Your files are the same. What you install \
             or change in the system there is gone at the next restart."
        }
    }
}

fn card(system: &System) -> Element<'_, Message> {
    button(text(&system.name).size(theme::TEXT + 8))
        .width(Length::Fill)
        .padding(24)
        .style(theme::row(false, false))
        .on_press(Message::Ask(system.clone()))
        .into()
}

fn big_button(label: &str) -> button::Button<'_, Message> {
    button(
        text(label)
            .size(theme::TEXT + 4)
            .width(Length::Fill)
            .center(),
    )
    .width(Length::Fill)
    .padding(28)
}

pub fn run() -> iced::Result {
    let window = window::Settings {
        size: iced::Size::new(720.0, 560.0),
        platform_specific: window::settings::PlatformSpecific {
            // The name of the desktop entry, which gives the window its icon.
            application_id: "inayos-multi-boot".to_owned(),
            ..Default::default()
        },
        ..window::Settings::default()
    };
    iced::application(
        || App::new(machine::systems(), machine::runs_previous()),
        App::update,
        App::view,
    )
    .title("InayOS Multi-Boot")
    .theme(|_: &App| theme::theme())
    .subscription(App::subscription)
    .window(window)
    .default_font(theme::FONT)
    .settings(iced::Settings {
        default_text_size: theme::TEXT.into(),
        antialiasing: true,
        ..iced::Settings::default()
    })
    .run()
}
