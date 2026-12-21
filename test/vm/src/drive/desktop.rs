//! Drives the Windows guest through its logged-in desktop, where the installer runs
//! unelevated as it does for a person. A scheduled task starts each command in a console
//! window of the desktop session, with its output copied to a log file that the xtask reads
//! over SSH. A script in the same console types the answers, and Alt+Y pressed through QMP
//! answers the elevation prompts.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use super::{DriveError, Driver, MAX_PASSWORD_PROMPTS, TIMEOUT, answer_text, check_exit};
use crate::answers::{Answers, Response};
use crate::os::{GUEST_PASSWORD, WINDOWS_TOOL_DIR};
use crate::ssh::Guest;
use crate::vm::Vm;

const POLL: Duration = Duration::from_secs(3);
/// The elevation prompt takes a moment to close after Yes. It is not pressed again sooner.
const CONSENT_REPEAT: Duration = Duration::from_secs(10);
/// How many times Yes is pressed on a prompt before it is taken for a minimized one.
const CONSENT_PLAIN_PRESSES: u32 = 2;
/// How long a prompt opened from the taskbar takes to show.
const CONSENT_SHOW: Duration = Duration::from_secs(2);
/// A prompt still open after this long is one that the xtask cannot answer.
const CONSENT_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// The taskbar needs a moment between two keys.
const KEY_PAUSE: Duration = Duration::from_millis(600);
const TASK: &str = "inayos-vm";
const TYPE_ANSWERS_SCRIPT: &str = include_str!("../../scenario/windows/type-answers.ps1");

/// An open elevation prompt, told from the next one by the process that shows it.
struct Consent {
    process: String,
    seen: Instant,
    presses: u32,
}

pub struct Desktop<'a> {
    guest: &'a Guest,
    answers: &'a Answers,
    /// A host folder for the files copied into the guest.
    scratch: PathBuf,
}

impl<'a> Desktop<'a> {
    pub fn new(guest: &'a Guest, answers: &'a Answers, scratch: PathBuf) -> Desktop<'a> {
        Desktop {
            guest,
            answers,
            scratch,
        }
    }

    fn start(&self, command: &str) -> Result<(), DriveError> {
        let output = format!(r"{WINDOWS_TOOL_DIR}\output.log");
        let exit = format!(r"{WINDOWS_TOOL_DIR}\exit.txt");
        let answer = format!(r"{WINDOWS_TOOL_DIR}\answer.txt");
        let typing = format!(r"{WINDOWS_TOOL_DIR}\type-answers.ps1");
        let script = format!(
            "@echo off\r\n\
             cd /d \"%USERPROFILE%\"\r\n\
             start \"\" /b powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass \
             -File \"{typing}\" {WINDOWS_TOOL_DIR} < nul > nul 2>&1\r\n\
             {command} > \"{output}\" 2>&1\r\n\
             (echo %ERRORLEVEL%)> \"{exit}\"\r\n"
        );
        fs::create_dir_all(&self.scratch)
            .map_err(|error| DriveError::Io(self.scratch.clone(), error))?;
        let write = |name: &str, contents: &str| {
            let path = self.scratch.join(name);
            fs::write(&path, contents).map_err(|error| DriveError::Io(path.clone(), error))?;
            Ok::<_, DriveError>(path)
        };
        let local = write("run.cmd", &script)?;
        let local_typing = write("type-answers.ps1", TYPE_ANSWERS_SCRIPT)?;

        self.guest.run(&format!(
            "(if not exist {WINDOWS_TOOL_DIR} mkdir {WINDOWS_TOOL_DIR}) & \
             (if exist \"{output}\" del \"{output}\") & \
             (if exist \"{answer}\" del \"{answer}\") & \
             (if exist \"{exit}\" del \"{exit}\")"
        ))?;
        let run = format!(r"{WINDOWS_TOOL_DIR}\run.cmd");
        self.guest.copy_to(&local, &run.replace('\\', "/"))?;
        self.guest
            .copy_to(&local_typing, &typing.replace('\\', "/"))?;
        // An interactive task of the logged-in user runs in that user's desktop session,
        // unelevated, and needs no stored password.
        self.guest.run(&format!(
            "powershell.exe -NoLogo -NoProfile -NonInteractive -Command \"\
             $action = New-ScheduledTaskAction -Execute 'cmd.exe' -Argument '/c {run}'; \
             $principal = New-ScheduledTaskPrincipal -UserId $env:USERNAME -LogonType Interactive -RunLevel Limited; \
             Register-ScheduledTask -TaskName {TASK} -Action $action -Principal $principal -Force | Out-Null; \
             Start-ScheduledTask -TaskName {TASK}\""
        ))?;
        Ok(())
    }

    fn output(&self) -> Result<String, DriveError> {
        let text = self.guest.run(&format!(
            r#"if exist "{WINDOWS_TOOL_DIR}\output.log" type "{WINDOWS_TOOL_DIR}\output.log""#
        ))?;
        Ok(text.replace('\r', ""))
    }

    fn exit_code(&self) -> Result<Option<i32>, DriveError> {
        let text = self.guest.run(&format!(
            r#"if exist "{WINDOWS_TOOL_DIR}\exit.txt" type "{WINDOWS_TOOL_DIR}\exit.txt""#
        ))?;
        Ok(text.trim().parse().ok())
    }

    /// Hands `text` to the script that types it, with Enter, into the installer's console.
    fn type_answer(&self, text: &str) -> Result<(), DriveError> {
        // The move makes the whole file appear at once.
        self.guest.run(&format!(
            r"(echo {text})> {WINDOWS_TOOL_DIR}\answer.new & move /y {WINDOWS_TOOL_DIR}\answer.new {WINDOWS_TOOL_DIR}\answer.txt"
        ))?;
        Ok(())
    }

    /// The process ID of the open elevation prompt.
    fn open_consent(&self) -> Result<Option<String>, DriveError> {
        let text = self
            .guest
            .run(r#"tasklist /FI "IMAGENAME eq consent.exe" /NH"#)?;
        Ok(consent_process(&text))
    }

    /// Answers Yes to an open elevation prompt. When another window got keys just before,
    /// Windows opens the prompt minimized, and Alt+Y goes to that window instead. The prompt
    /// is then the last button of the taskbar. Enter on a prompt that shows means No, so the
    /// taskbar is used only after plain presses did nothing.
    fn press_yes(&self, vm: &mut Vm, earlier_presses: u32) -> Result<(), DriveError> {
        if earlier_presses >= CONSENT_PLAIN_PRESSES {
            println!("vm: opening the minimized elevation prompt");
            for keys in [&["meta_l", "t"][..], &["end"], &["ret"]] {
                vm.qmp()?.send_keys(keys)?;
                thread::sleep(KEY_PAUSE);
            }
            thread::sleep(CONSENT_SHOW);
        }
        println!("vm: pressing Yes on the elevation prompt");
        vm.qmp()?.send_keys(&["alt", "y"])?;
        Ok(())
    }

    fn remove_task(&self) {
        // A task left behind is replaced by the next command, so a failure here changes nothing.
        let _ = self.guest.run(&format!(
            "powershell.exe -NoLogo -NoProfile -NonInteractive -Command \
             \"Unregister-ScheduledTask -TaskName {TASK} -Confirm:$false\""
        ));
    }
}

impl Driver for Desktop<'_> {
    fn run(&mut self, vm: &mut Vm, command: &str, log: &Path) -> Result<String, DriveError> {
        self.start(command)?;
        let mut output = String::new();
        let result = self.follow(vm, command, log, &mut output);
        fs::write(log, &output).map_err(|error| DriveError::Io(log.to_owned(), error))?;
        self.remove_task();
        result.map(|()| output)
    }
}

impl Desktop<'_> {
    /// Watches the started command until it ends, keeping its output so far in `output`.
    fn follow(
        &self,
        vm: &mut Vm,
        command: &str,
        log: &Path,
        output: &mut String,
    ) -> Result<(), DriveError> {
        let deadline = Instant::now() + TIMEOUT;
        let mut answered = 0;
        let mut passwords = 0;
        let mut consent: Option<Consent> = None;
        let mut consent_pressed: Option<Instant> = None;
        loop {
            thread::sleep(POLL);
            vm.check_running().map_err(DriveError::VmStopped)?;

            consent = self.open_consent()?.map(|process| match consent.take() {
                Some(known) if known.process == process => known,
                _ => Consent {
                    process,
                    seen: Instant::now(),
                    presses: 0,
                },
            });
            if let Some(prompt) = &mut consent {
                if prompt.seen.elapsed() >= CONSENT_TIMEOUT {
                    return Err(DriveError::ConsentStuck {
                        log: log.to_owned(),
                    });
                }
                if consent_pressed.is_none_or(|pressed| pressed.elapsed() >= CONSENT_REPEAT) {
                    self.press_yes(vm, prompt.presses)?;
                    prompt.presses += 1;
                    consent_pressed = Some(Instant::now());
                }
            }

            // The exit code is read first, so the output read after it is complete.
            let exit = self.exit_code()?;
            *output = self.output()?;
            if let Some(code) = exit {
                return check_exit(command, Some(code), log);
            }

            // Only the output since the last answer can hold a waiting prompt. The answers
            // typed into the console do not reach the log file.
            let typed = match self.answers.respond(output.get(answered..).unwrap_or("")) {
                Response::Wait => None,
                Response::Password => {
                    passwords += 1;
                    if passwords > MAX_PASSWORD_PROMPTS {
                        return Err(DriveError::PasswordRefused {
                            log: log.to_owned(),
                        });
                    }
                    Some(GUEST_PASSWORD)
                }
                Response::Answer { question, yes } => {
                    println!(
                        "vm: answering {} to: {question}",
                        if yes { "yes" } else { "no" }
                    );
                    Some(answer_text(yes).trim_end())
                }
                Response::Stop(question) => {
                    return Err(DriveError::UnknownQuestion {
                        question,
                        log: log.to_owned(),
                    });
                }
            };
            if let Some(typed) = typed {
                self.type_answer(typed)?;
                answered = output.len();
            }
            if Instant::now() >= deadline {
                return Err(DriveError::Timeout {
                    command: command.to_owned(),
                    log: log.to_owned(),
                });
            }
        }
    }
}

/// The process ID in the line that `tasklist` prints for `consent.exe`.
fn consent_process(tasklist: &str) -> Option<String> {
    tasklist.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        fields
            .next()?
            .eq_ignore_ascii_case("consent.exe")
            .then(|| fields.next().map(str::to_owned))?
    })
}

#[cfg(test)]
mod tests {
    use super::consent_process;

    #[test]
    fn an_elevation_prompt_is_known_by_its_process() {
        let open =
            "\r\nconsent.exe                   7368 Console                    1     16,768 K\r\n";
        assert_eq!(consent_process(open).as_deref(), Some("7368"));
        let closed = "INFO: No tasks are running which match the specified criteria.\r\n";
        assert_eq!(consent_process(closed), None);
    }
}
