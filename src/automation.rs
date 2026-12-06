use std::{future::pending, io, thread, time::Duration};

use tokio::{
    sync::{mpsc, watch},
    time::{Instant, sleep_until},
};

use crate::{
    discord::{self, Presence},
    routing::{Backend, Fault, Router, Store},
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
        match presence {
            Presence::InVoice => {
                self.deadline = None;
                self.in_session = true;
            }
            Presence::VoiceConnecting => self.deadline = None,
            Presence::Outside if self.in_session && self.deadline.is_none() => {
                self.deadline = Some(now + EXIT_GRACE);
            }
            _ => {}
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

struct Controller<B, S> {
    router: Option<Router<B, S>>,
    cycle: VoiceCycle,
    status: Status,
    target: Option<String>,
    recovery: bool,
}

impl<B: Backend, S: Store> Controller<B, S> {
    fn new(router: Option<Router<B, S>>, recovery: bool, open_error: Option<Fault>) -> Self {
        let mut status = Status::default();
        if recovery {
            status.phase = Phase::Recovery;
            status.can_restore = true;
        } else if let Some(error) = open_error {
            status.phase = Phase::Blocked(error);
        }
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

fn open_controller() -> Controller<WindowsRoute, DiskJournal> {
    match DiskJournal::open() {
        Ok((disk, journal)) => {
            let recovery = journal.is_some();
            Controller::new(
                Some(Router::new(WindowsRoute, disk, journal)),
                recovery,
                None,
            )
        }
        Err(error) => Controller::new(None, false, Some(error)),
    }
}

async fn run(mut commands: mpsc::Receiver<Command>, updates: watch::Sender<Status>) {
    let (link, link_rx) = mpsc::channel(4);
    let (voice, mut voice_rx) = mpsc::channel(16);
    let discord_worker = tokio::spawn(discord::supervise(link_rx, voice));
    let mut controller = open_controller();
    updates.send_replace(controller.status);

    run_loop(
        &mut commands,
        &mut voice_rx,
        &updates,
        &mut controller,
        &link,
    )
    .await;

    discord_worker.abort();
    if !controller.recovery {
        controller.restore();
    }
}

async fn run_loop<B: Backend, S: Store>(
    commands: &mut mpsc::Receiver<Command>,
    voice_rx: &mut mpsc::Receiver<Presence>,
    updates: &watch::Sender<Status>,
    controller: &mut Controller<B, S>,
    link: &mpsc::Sender<discord::Command>,
) {
    while !commands.is_closed() {
        if !step(commands, voice_rx, controller, link).await {
            break;
        }
        publish(updates, controller);
    }
}

// A ready reentry already sitting in `voice_rx` must be consumed before a
// simultaneously-expired exit deadline is allowed to trigger a restore, and a
// pending user command takes priority over both: `biased` makes the branch
// order below authoritative instead of Tokio's random pick among ready arms.
async fn step<B: Backend, S: Store>(
    commands: &mut mpsc::Receiver<Command>,
    voice_rx: &mut mpsc::Receiver<Presence>,
    controller: &mut Controller<B, S>,
    link: &mpsc::Sender<discord::Command>,
) -> bool {
    tokio::select! {
        biased;
        command = commands.recv() => match command {
            None => return false,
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
    true
}

fn publish<B: Backend, S: Store>(
    updates: &watch::Sender<Status>,
    controller: &mut Controller<B, S>,
) {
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

async fn wait_for_exit(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routing::{Journal, Role, Route};
    use std::{cell::RefCell, rc::Rc};

    struct FakeBackend {
        actual: Rc<RefCell<[String; 3]>>,
    }

    impl Backend for FakeBackend {
        fn read(&mut self) -> Result<Route, Fault> {
            Ok(Route(self.actual.borrow().clone()))
        }
        fn check(&mut self, _endpoint: &str) -> Result<(), Fault> {
            Ok(())
        }
        fn write(&mut self, role: Role, endpoint: &str) -> Result<(), Fault> {
            let index = match role {
                Role::Console => 0,
                Role::Multimedia => 1,
                Role::Communications => 2,
            };
            self.actual.borrow_mut()[index] = endpoint.to_owned();
            Ok(())
        }
    }

    #[derive(Default)]
    struct FakeStore;

    impl Store for FakeStore {
        fn save(&mut self, _journal: &Journal) -> Result<(), Fault> {
            Ok(())
        }
        fn remove(&mut self) -> Result<(), Fault> {
            Ok(())
        }
    }

    struct Harness {
        commands: mpsc::Sender<Command>,
        commands_rx: mpsc::Receiver<Command>,
        voice: mpsc::Sender<Presence>,
        voice_rx: mpsc::Receiver<Presence>,
        link_rx: mpsc::Receiver<discord::Command>,
        link: mpsc::Sender<discord::Command>,
        updates: watch::Sender<Status>,
        controller: Controller<FakeBackend, FakeStore>,
        backend: Rc<RefCell<[String; 3]>>,
    }

    impl Harness {
        fn new(initial: [&str; 3]) -> Self {
            let (commands, commands_rx) = mpsc::channel(4);
            let (voice, voice_rx) = mpsc::channel(16);
            let (link, link_rx) = mpsc::channel(4);
            let (updates, _) = watch::channel(Status::default());
            let backend = Rc::new(RefCell::new(initial.map(str::to_owned)));
            let router = Router::new(
                FakeBackend {
                    actual: backend.clone(),
                },
                FakeStore,
                None,
            );
            Self {
                commands,
                commands_rx,
                voice,
                voice_rx,
                link_rx,
                link,
                updates,
                controller: Controller::new(Some(router), false, None),
                backend,
            }
        }

        // Mirrors exactly one turn of `run_loop`: the same `step` the
        // production loop calls, immediately followed by the same `publish`.
        async fn step(&mut self) -> bool {
            let advanced = step(
                &mut self.commands_rx,
                &mut self.voice_rx,
                &mut self.controller,
                &self.link,
            )
            .await;
            if advanced {
                publish(&self.updates, &mut self.controller);
            }
            advanced
        }
    }

    #[tokio::test(start_paused = true)]
    async fn switch_then_confirmed_exit_restores_exactly_once() {
        let mut harness = Harness::new(["desk", "amp", "speakers"]);
        harness.voice.send(Presence::Outside).await.unwrap();
        assert!(harness.step().await);
        harness
            .commands
            .send(Command::Target("headset".into()))
            .await
            .unwrap();
        assert!(harness.step().await);
        harness.commands.send(Command::Arm(true)).await.unwrap();
        assert!(harness.step().await);

        harness.voice.send(Presence::VoiceConnecting).await.unwrap();
        assert!(harness.step().await);
        assert_eq!(harness.controller.status.phase, Phase::Idle);
        assert_eq!(harness.controller.status.audio_revision, 0);
        assert_eq!(*harness.backend.borrow(), ["desk", "amp", "speakers"]);

        harness.voice.send(Presence::InVoice).await.unwrap();
        assert!(harness.step().await);
        assert_eq!(harness.controller.status.phase, Phase::Applied);
        assert_eq!(harness.controller.status.audio_revision, 1);

        harness.voice.send(Presence::Outside).await.unwrap();
        assert!(harness.step().await);
        assert!(harness.controller.cycle.deadline.is_some());

        tokio::time::advance(EXIT_GRACE).await;
        assert!(harness.step().await);

        assert_eq!(harness.controller.status.phase, Phase::Idle);
        assert_eq!(harness.controller.status.audio_revision, 2);
        assert!(!harness.controller.status.can_restore);
        assert_eq!(*harness.backend.borrow(), ["desk", "amp", "speakers"]);
        drop(harness.link_rx);
    }

    #[tokio::test(start_paused = true)]
    async fn a_reentry_already_queued_wins_over_a_simultaneously_expired_deadline() {
        let mut harness = Harness::new(["desk", "amp", "speakers"]);
        harness.voice.send(Presence::Outside).await.unwrap();
        assert!(harness.step().await);
        harness
            .commands
            .send(Command::Target("headset".into()))
            .await
            .unwrap();
        assert!(harness.step().await);
        harness.commands.send(Command::Arm(true)).await.unwrap();
        assert!(harness.step().await);
        harness.voice.send(Presence::InVoice).await.unwrap();
        assert!(harness.step().await);
        assert_eq!(harness.controller.status.phase, Phase::Applied);

        // Repeat the race many times: with the old unbiased `select!`, each
        // repetition has roughly even odds of applying the restore early, so
        // a single pass could pass by chance. The fixed, biased order makes
        // every one of these deterministic.
        for _ in 0..25 {
            harness.voice.send(Presence::Outside).await.unwrap();
            assert!(harness.step().await);
            let deadline = harness.controller.cycle.deadline.expect("exit scheduled");

            // The reentry is already sitting in the channel *before* the
            // deadline is made ready, exactly like Discord reporting the
            // voice channel again just as the grace period elapses.
            harness.voice.send(Presence::VoiceConnecting).await.unwrap();
            tokio::time::advance(deadline - Instant::now()).await;

            assert!(harness.step().await);
            assert_eq!(
                harness.controller.status.phase,
                Phase::Applied,
                "a buffered reentry must cancel the exit before the timer is allowed to restore"
            );
            assert_eq!(harness.controller.status.audio_revision, 1);
            assert!(harness.controller.status.can_restore);
            assert!(harness.controller.cycle.deadline.is_none());
            harness.voice.send(Presence::InVoice).await.unwrap();
            assert!(harness.step().await);
            assert_eq!(harness.controller.status.audio_revision, 1);
        }

        // The grace timer still works for a real, unanswered exit.
        harness.voice.send(Presence::Outside).await.unwrap();
        assert!(harness.step().await);
        tokio::time::advance(EXIT_GRACE).await;
        assert!(harness.step().await);
        assert_eq!(harness.controller.status.phase, Phase::Idle);
        assert_eq!(harness.controller.status.audio_revision, 2);
        drop(harness.link_rx);
    }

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
