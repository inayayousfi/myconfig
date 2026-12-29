//! How a run talks to the person.
use std::process::{Command, ExitStatus};

/// A yes or no question that nobody could answer, such as in a script with no terminal.
#[derive(Debug)]
pub struct Unanswered {
    pub question: String,
}

impl std::fmt::Display for Unanswered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "no answer to: {}", self.question)
    }
}

impl std::error::Error for Unanswered {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Install,
    Verify,
    Remove,
    Update,
}

#[derive(Debug)]
pub enum Event {
    Started {
        module: String,
        step: Step,
    },
    Finished {
        module: String,
        step: Step,
        error: Option<String>,
    },
    /// The runner did not install the module, because a module it needs is not in place
    /// or because nobody could answer its question.
    Skipped {
        module: String,
        reason: String,
    },
    /// The module verified because the person declined its install, so nothing of it is
    /// installed.
    Declined {
        module: String,
    },
}

/// How a run talks to the person: the screen or the plain command line.
pub trait Interaction {
    /// One line of command output.
    fn output(&self, line: &str);
    /// A message the person should read, such as a step that needs a new login.
    fn note(&self, message: &str);
    fn confirm(&self, question: &str) -> Result<bool, Unanswered>;
    /// Whether `with_terminal` has a terminal to give.
    fn has_terminal(&self) -> bool;
    /// Gives the whole terminal to a program, then takes it back.
    fn with_terminal(&self, command: &mut Command) -> std::io::Result<ExitStatus>;
    fn event(&self, event: Event);
}
