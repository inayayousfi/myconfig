//! The list where a person ticks the updates to run.
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use inayos_system::SystemResult;
use ratatui::{
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style, Stylize},
    text::Line,
    widgets::{Block, List, ListItem, ListState},
};

use crate::Update;

const PINK: Color = Color::Rgb(255, 78, 173);

/// The list and what is ticked in it.
struct Choice {
    ticked: Vec<bool>,
    list: ListState,
}

/// What a key ends the list with.
#[derive(Debug, PartialEq, Eq)]
enum End {
    Start,
    Leave,
}

impl Choice {
    fn new(count: usize) -> Self {
        Self {
            ticked: vec![true; count],
            list: ListState::default().with_selected(Some(0)),
        }
    }

    fn press(&mut self, key: KeyCode, control: bool) -> Option<End> {
        let last = self.ticked.len().saturating_sub(1);
        let selected = self.list.selected().unwrap_or(0);
        match key {
            KeyCode::Char('c') if control => return Some(End::Leave),
            KeyCode::Char('q') | KeyCode::Esc => return Some(End::Leave),
            KeyCode::Enter => return Some(End::Start),
            KeyCode::Down | KeyCode::Char('j') => self.list.select(Some((selected + 1).min(last))),
            KeyCode::Up | KeyCode::Char('k') => self.list.select(Some(selected.saturating_sub(1))),
            KeyCode::Char(' ') => {
                if let Some(ticked) = self.ticked.get_mut(selected) {
                    *ticked = !*ticked;
                }
            }
            _ => {}
        }
        None
    }
}

/// Shows `updates`, all ticked, and returns the ticked ones, or nothing when the person
/// leaves the list.
pub(crate) fn choose<'a>(updates: &[&'a Update]) -> SystemResult<Option<Vec<&'a Update>>> {
    let mut choice = Choice::new(updates.len());
    let mut terminal = ratatui::init();
    let end = loop {
        let drawn = terminal.draw(|frame| {
            let [list_area, footer_area] =
                Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).areas(frame.area());
            let items: Vec<ListItem> = updates
                .iter()
                .zip(&choice.ticked)
                .map(|(update, ticked)| {
                    let mark = if *ticked { "[x]" } else { "[ ]" };
                    ListItem::new(format!("{mark} {}", update.title))
                })
                .collect();
            let list = List::new(items)
                .block(
                    Block::bordered()
                        .title(" InayOS updates ")
                        .border_style(Style::new().fg(PINK)),
                )
                .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
            frame.render_stateful_widget(list, list_area, &mut choice.list);
            frame.render_widget(
                Line::raw(" space toggle  enter update  q quit").fg(Color::Gray),
                footer_area,
            );
        });
        if let Err(error) = drawn {
            break Err(error);
        }
        match event::read() {
            Ok(Event::Key(key)) if key.kind == KeyEventKind::Press => {
                let control = key.modifiers.contains(KeyModifiers::CONTROL);
                if let Some(end) = choice.press(key.code, control) {
                    break Ok(end);
                }
            }
            Ok(_) => {}
            Err(error) => break Err(error),
        }
    };
    ratatui::restore();
    Ok(match end? {
        End::Leave => None,
        End::Start => Some(
            updates
                .iter()
                .zip(&choice.ticked)
                .filter(|(_, ticked)| **ticked)
                .map(|(update, _)| *update)
                .collect(),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_unticks_the_selected_update_and_enter_starts() {
        let mut choice = Choice::new(2);
        assert_eq!(choice.press(KeyCode::Down, false), None);
        assert_eq!(choice.press(KeyCode::Down, false), None);
        assert_eq!(choice.press(KeyCode::Char(' '), false), None);
        assert_eq!(choice.ticked, [true, false]);
        assert_eq!(choice.press(KeyCode::Enter, false), Some(End::Start));
        assert_eq!(choice.press(KeyCode::Char('c'), true), Some(End::Leave));
    }
}
