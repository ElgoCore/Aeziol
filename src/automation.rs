use std::{future::pending, io, thread, time::Duration};

use tokio::{
    sync::{mpsc, watch},
    time::{Instant, sleep_until},
};

use crate::{
    discord::{self, Presence},
    routing::{Fault, Router},
    windows_route::{DiskJournal, WindowsRoute},
};

const EXIT_GRACE: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Applied,
    AlreadyOnTarget,
    Recovery,
    Blocked(Fault),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub presence: Presence,
    pub armed: bool,
    pub phase: Phase,
    pub can_restore: bool,
    pub audio_revision: u64,
}

#[derive(Clone)]
pub enum Command {
    Link,
    Forget,
    Arm(bool),
    Target(String),
    Restore,
}

pub struct Service {
    commands: Option<mpsc::Sender<Command>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Service {
    pub fn start() -> io::Result<(Self, watch::Receiver<Status>)> {
        let (command_tx, command_rx) = mpsc::channel(24);
        let (status_tx, status_rx) = watch::channel(Status::default());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let thread = thread::Builder::new()
            .name("Aeziol automation".into())
            .spawn(move || {
                runtime.block_on(run(command_rx, status_tx));
                runtime.shutdown_timeout(Duration::from_millis(100));
            })?;
        Ok((
            Self {
                commands: Some(command_tx),
                thread: Some(thread),
            },
            status_rx,
        ))
    }

    pub fn send(&self, command: Command) -> bool {
        self.commands
            .as_ref()
            .is_some_and(|sender| sender.try_send(command).is_ok())
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.commands.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Default)]
struct VoiceCycle {
    in_session: bool,
    attempted: bool,
    deadline: Option<Instant>,
}

impl VoiceCycle {
    fn update(&mut self, presence: Presence, now: Instant) {
        if presence == Presence::InVoice {
            self.deadline = None;
            self.in_session = true;
        } else if presence == Presence::Outside && self.in_session && self.deadline.is_none() {
            self.deadline = Some(now + EXIT_GRACE);
        }
    }

    fn expire(&mut self) {
        *self = Self::default();
    }

    fn start_once(&mut self, presence: Presence) -> bool {
        if presence != Presence::InVoice || self.attempted {
            return false;
        }
        self.attempted = true;
        true
    }
}

struct Controller {
    router: Option<Router<WindowsRoute, DiskJournal>>,
    cycle: VoiceCycle,
    status: Status,
    target: Option<String>,
    recovery: bool,
}

impl Controller {
    fn new() -> Self {
        let mut status = Status::default();
        let (router, recovery) = match DiskJournal::open() {
            Ok((disk, journal)) => {
                let recovery = journal.is_some();
                if recovery {
                    status.phase = Phase::Recovery;
                    status.can_restore = true;
                }
                (Some(Router::new(WindowsRoute, disk, journal)), recovery)
            }
            Err(error) => {
                status.phase = Phase::Blocked(error);
                (None, false)
            }
        };
        Self {
            router,
            cycle: VoiceCycle::default(),
            status,
            target: None,
            recovery,
        }
    }

    fn update_presence(&mut self, presence: Presence) {
        if presence == self.status.presence {
            return;
        }
        self.status.presence = presence;
        self.cycle.update(presence, Instant::now());
        self.try_switch();
    }

    fn try_switch(&mut self) {
        let (Some(router), Some(target)) = (&mut self.router, &self.target) else {
            return;
        };
        if !self.status.armed
            || self.recovery
            || router.pending()
            || !self.cycle.start_once(self.status.presence)
        {
            return;
        }
        self.status.phase = match router.switch(target) {
            Ok(()) if router.pending() => Phase::Applied,
            Ok(()) => Phase::AlreadyOnTarget,
            Err(error) => {
                self.recovery = router.pending();
                Phase::Blocked(error)
            }
        };
        self.status.audio_revision += 1;
    }

    fn restore(&mut self) {
        let Some(router) = self.router.as_mut() else {
            return;
        };
        let had_route = router.pending();
        self.status.phase = match router.restore() {
            Ok(()) => {
                self.recovery = false;
                Phase::Idle
            }
            Err(error) => {
                self.recovery = router.pending();
                Phase::Blocked(error)
            }
        };
        if had_route {
            self.status.audio_revision += 1;
        }
    }

    fn set_armed(&mut self, armed: bool) {
        if armed
            && (self.router.is_none()
                || self.recovery
                || self.target.is_none()
                || !matches!(self.status.presence, Presence::InVoice | Presence::Outside))
        {
            return;
        }
        if self.status.armed == armed {
            return;
        }
        self.status.armed = armed;
        if armed {
            self.try_switch();
        } else if !self.recovery {
            self.restore();
        }
    }

    fn expire(&mut self) {
        self.cycle.expire();
        if !self.recovery {
            self.restore();
        }
    }
}

async fn run(mut commands: mpsc::Receiver<Command>, updates: watch::Sender<Status>) {
    let (link, link_rx) = mpsc::channel(4);
    let (voice, mut voice_rx) = mpsc::channel(16);
    let discord_worker = tokio::spawn(discord::supervise(link_rx, voice));
    let mut controller = Controller::new();
    updates.send_replace(controller.status);

    while !commands.is_closed() {
        tokio::select! {
            command = commands.recv() => match command {
                None => break,
                Some(Command::Link) => {
                    let _ = link.try_send(discord::Command::Connect);
                }
                Some(Command::Forget) => {
                    controller.set_armed(false);
                    let _ = link.try_send(discord::Command::Forget);
                }
                Some(Command::Target(id)) => {
                    controller.target = Some(id);
                }
                Some(Command::Arm(armed)) => controller.set_armed(armed),
                Some(Command::Restore) => {
                    if controller.cycle.in_session { controller.cycle.attempted = true; }
                    controller.restore();
                }
            },
            Some(presence) = voice_rx.recv() => controller.update_presence(presence),
            () = wait_for_exit(controller.cycle.deadline) => controller.expire(),
        }
        controller.status.can_restore = controller.router.as_ref().is_some_and(Router::pending);
        let status = controller.status;
        updates.send_if_modified(|previous| {
            if *previous == status {
                return false;
            }
            *previous = status;
            true
        });
    }

    discord_worker.abort();
    if !controller.recovery {
        controller.restore();
    }
}

async fn wait_for_exit(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_channel_switch_cancels_the_restore_without_a_second_switch() {
        let mut cycle = VoiceCycle::default();
        let now = Instant::now();
        cycle.update(Presence::InVoice, now);
        assert!(cycle.start_once(Presence::InVoice));
        cycle.update(Presence::Outside, now);
        assert_eq!(cycle.deadline, Some(now + EXIT_GRACE));
        cycle.update(Presence::InVoice, now + Duration::from_millis(800));
        assert_eq!(cycle.deadline, None);
        assert!(!cycle.start_once(Presence::InVoice));
        cycle.update(Presence::Outside, now + Duration::from_secs(1));
        cycle.expire();
        cycle.update(Presence::InVoice, now + Duration::from_secs(4));
        assert!(cycle.start_once(Presence::InVoice));
    }

    #[test]
    fn reconnect_after_a_lost_pipe_does_not_schedule_a_restore_or_switch_again() {
        let mut cycle = VoiceCycle::default();
        let now = Instant::now();
        cycle.update(Presence::InVoice, now);
        assert!(cycle.start_once(Presence::InVoice));
        cycle.update(Presence::Offline, now);
        cycle.update(Presence::Connecting, now + Duration::from_secs(8));
        assert_eq!(cycle.deadline, None);
        cycle.update(Presence::InVoice, now + Duration::from_secs(10));
        assert!(!cycle.start_once(Presence::InVoice));
    }
}
