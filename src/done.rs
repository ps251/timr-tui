use crate::{
    args::Args,
    common::{ClockDescription, ClockName, ClockTypeId, Toggle},
    config::{DoneCommand, Settings},
    storage::AppStorage,
};
#[cfg(feature = "sound")]
use crate::{args::SoundArg, sound::Sound};
use std::process::Stdio;
use tokio::task::JoinHandle;
use tracing::error;

/// What happens when a clock is done: desktop notification, done command and sound
pub struct OnDone {
    pub notification: Toggle,
    /// Reminder of a countdown
    pub reminder: Option<String>,
    pub command: Option<DoneCommand>,
    pub command_toggle: Toggle,
    #[cfg_attr(not(feature = "sound"), allow(dead_code))]
    pub command_with_sound: bool,
    pub sound_toggle: Toggle,
    #[cfg(feature = "sound")]
    pub sound: Option<Sound>,
}

/// Effects of `OnDone::run` which are still running
#[derive(Default)]
pub struct DoneTasks {
    pub command: Option<DoneCommandTask>,
    #[cfg(feature = "sound")]
    pub sound: Option<std::thread::JoinHandle<()>>,
}

impl OnDone {
    /// Merges `Args`, `AppStorage` and `Settings` (`Args` wins)
    pub fn new(args: &Args, stg: &AppStorage, settings: Settings) -> Self {
        Self {
            notification: args.notification.unwrap_or(stg.notification),
            reminder: args.reminder.clone(),
            command: args
                .done_command
                .clone()
                .map(DoneCommand::from)
                .or(settings.done_command),
            command_toggle: stg.done_command,
            command_with_sound: settings.done_command_with_sound,
            #[cfg(feature = "sound")]
            sound_toggle: args.sound.as_ref().map_or(stg.sound, SoundArg::toggle),
            // without sound: keep the stored value for builds with sound
            #[cfg(not(feature = "sound"))]
            sound_toggle: stg.sound,
            #[cfg(feature = "sound")]
            sound: Sound::new(match &args.sound {
                Some(SoundArg::File(path)) => Some(path.clone()),
                _ => None,
            })
            .ok(),
        }
    }

    pub fn run(
        &self,
        type_id: ClockTypeId,
        name: ClockName,
        description: Option<ClockDescription>,
    ) -> DoneTasks {
        let is_countdown = matches!(type_id, ClockTypeId::Countdown);
        let reminder = self.reminder.as_deref().filter(|_| is_countdown);
        if self.notification == Toggle::On || reminder.is_some() {
            let msg = match type_id {
                ClockTypeId::Timer => format!("{name} stopped by reaching its maximum value."),
                _ => match description {
                    Some(desc) => format!("{name} {desc} done!"),
                    None => format!("{name} done!"),
                },
            };
            let mut notification = notify_rust::Notification::new();
            notification.summary(&msg.to_uppercase());
            if let Some(reminder) = reminder {
                notification.body(&notification_body(reminder));
            }
            if let Err(err) = notification.show() {
                error!("on_done {name} error: {err}");
            }
        };

        let command = self
            .command
            .as_ref()
            .filter(|_| is_countdown && self.command_toggle == Toggle::On);

        DoneTasks {
            command: command.and_then(|cmd| DoneCommandTask::spawn(cmd, reminder)),
            #[cfg(feature = "sound")]
            sound: self
                .sound
                .as_ref()
                .filter(|_| {
                    self.sound_toggle == Toggle::On
                        && (command.is_none() || self.command_with_sound)
                })
                .map(Sound::play),
        }
    }
}

impl DoneTasks {
    /// Waits until the sound and the done command are finished
    pub async fn wait(&mut self) {
        if let Some(command) = &mut self.command {
            command.wait().await;
        }
        #[cfg(feature = "sound")]
        if let Some(sound) = self.sound.take() {
            _ = tokio::task::spawn_blocking(move || sound.join()).await;
        }
    }

    /// Stops the done command and waits for its end.
    /// A sound stops with the end of the process.
    pub async fn stop(self) {
        if let Some(command) = self.command {
            command.stop().await;
        }
    }
}

/// Done command running in its own process group.
/// Dropping it stops the command incl. all its child processes.
pub struct DoneCommandTask {
    #[cfg_attr(not(unix), allow(dead_code))]
    pid: Option<u32>,
    task: JoinHandle<()>,
}

impl DoneCommandTask {
    /// Runs `cmd` in background with `reminder` as last argument
    fn spawn(cmd: &DoneCommand, reminder: Option<&str>) -> Option<Self> {
        let mut command = tokio::process::Command::new(&cmd.program);
        command
            .args(&cmd.args)
            .args(reminder)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        command.process_group(0);
        #[cfg(not(unix))]
        command.kill_on_drop(true);
        let program = cmd.program.display().to_string();
        match command.spawn() {
            Ok(mut child) => Some(Self {
                pid: child.id(),
                task: tokio::spawn(async move {
                    match child.wait().await {
                        Ok(status) if !status.success() => {
                            error!("done command {program} exited with {status}")
                        }
                        Err(err) => error!("done command {program} error: {err}"),
                        Ok(_) => {}
                    }
                }),
            }),
            Err(err) => {
                error!("done command {program} failed to start: {err}");
                None
            }
        }
    }

    pub async fn wait(&mut self) {
        if !self.task.is_finished() {
            _ = (&mut self.task).await;
        }
    }

    /// Stops the command and waits for its end
    async fn stop(mut self) {
        if self.task.is_finished() {
            return;
        }
        self.signal_group(Signal::Term);
        let grace = std::time::Duration::from_secs(2);
        if tokio::time::timeout(grace, &mut self.task).await.is_err() {
            self.signal_group(Signal::Kill);
        }
    }

    #[cfg(unix)]
    fn signal_group(&self, signal: Signal) {
        if let Some(pid) = self.pid.and_then(|pid| libc::pid_t::try_from(pid).ok()) {
            let signal = match signal {
                Signal::Term => libc::SIGTERM,
                Signal::Kill => libc::SIGKILL,
            };
            // SAFETY: plain syscall, `pid` is the id of the group created by `spawn`
            unsafe { libc::killpg(pid, signal) };
        }
    }

    #[cfg(not(unix))]
    fn signal_group(&self, _: Signal) {
        self.task.abort();
    }
}

impl Drop for DoneCommandTask {
    fn drop(&mut self) {
        if !self.task.is_finished() {
            self.signal_group(Signal::Term);
        }
    }
}

enum Signal {
    Term,
    Kill,
}

/// Escapes `text` if the notification server renders markup in bodies
fn notification_body(text: &str) -> String {
    #[cfg(all(unix, not(target_os = "macos")))]
    if notify_rust::get_capabilities().is_ok_and(|caps| caps.iter().any(|c| c == "body-markup")) {
        return escape_markup(text);
    }
    text.to_owned()
}

fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::escape_markup;

    #[test]
    fn escape_markup_keeps_text() {
        assert_eq!(
            escape_markup(r#"Tee & <Milch> "grün" $HOME"#),
            r#"Tee &amp; &lt;Milch&gt; "grün" $HOME"#
        );
    }
}
