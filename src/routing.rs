use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Console,
    Multimedia,
    Communications,
}

impl Role {
    pub const ALL: [Self; 3] = [Self::Console, Self::Multimedia, Self::Communications];

    const fn index(self) -> usize {
        match self {
            Self::Console => 0,
            Self::Multimedia => 1,
            Self::Communications => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route(pub [String; 3]);

impl Route {
    fn target(id: &str) -> Self {
        Self(std::array::from_fn(|_| id.to_owned()))
    }

    fn set(&mut self, role: Role, endpoint: &str) {
        self.0[role.index()] = endpoint.to_owned();
    }

    fn get(&self, role: Role) -> &str {
        &self.0[role.index()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Audio,
    Unavailable,
    Storage,
    Overridden,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Journal {
    previous: Route,
    expected: Route,
    writing: Option<(Role, String)>,
    #[serde(default)]
    released: [bool; 3],
}

impl Journal {
    pub fn is_valid(&self) -> bool {
        let valid = |id: &str| !id.is_empty() && id.len() <= 4096 && !id.contains('\0');
        self.previous
            .0
            .iter()
            .chain(&self.expected.0)
            .all(|id| valid(id))
            && self.writing.as_ref().is_none_or(|(_, id)| valid(id))
    }
}

pub trait Backend {
    fn read(&mut self) -> Result<Route, Fault>;
    fn check(&mut self, endpoint: &str) -> Result<(), Fault>;
    fn write(&mut self, role: Role, endpoint: &str) -> Result<(), Fault>;
}

pub trait Store {
    fn save(&mut self, journal: &Journal) -> Result<(), Fault>;
    fn remove(&mut self) -> Result<(), Fault>;
}

pub struct Router<B, S> {
    backend: B,
    store: S,
    journal: Option<Journal>,
}

impl<B: Backend, S: Store> Router<B, S> {
    pub fn new(backend: B, store: S, journal: Option<Journal>) -> Self {
        Self {
            backend,
            store,
            journal,
        }
    }

    pub fn pending(&self) -> bool {
        self.journal.is_some()
    }

    pub fn switch(&mut self, endpoint: &str) -> Result<(), Fault> {
        if self.pending() {
            return Err(Fault::Storage);
        }
        let target = Route::target(endpoint);
        self.backend.check(endpoint)?;
        let previous = self.backend.read()?;
        if previous == target {
            return Ok(());
        }
        let journal = Journal {
            expected: previous.clone(),
            previous,
            writing: None,
            released: [false; 3],
        };
        self.store.save(&journal)?;
        self.journal = Some(journal);
        match self.apply(&target, false) {
            Ok(()) => Ok(()),
            Err(error) => {
                // Even if Windows reports an error, a write may have taken effect.
                // Recover the roles we still own, with priority to the user's choices.
                let _ = self.restore();
                Err(error)
            }
        }
    }

    pub fn restore(&mut self) -> Result<(), Fault> {
        let Some(journal) = self.journal.as_ref() else {
            return Ok(());
        };
        let previous = journal.previous.clone();
        let actual = self.backend.read()?;
        if actual == previous {
            return self.clear();
        }

        self.apply(&previous, true)?;
        let overridden = self
            .journal
            .as_ref()
            .is_some_and(|journal| journal.released.contains(&true));
        self.clear()?;
        if overridden {
            Err(Fault::Overridden)
        } else {
            Ok(())
        }
    }

    fn clear(&mut self) -> Result<(), Fault> {
        self.store.remove()?;
        self.journal = None;
        Ok(())
    }

    fn apply(&mut self, destination: &Route, restoring: bool) -> Result<(), Fault> {
        let tx = self.journal.as_mut().expect("journal present");
        let mut failure = None;
        for role in Role::ALL {
            reconcile(tx, self.backend.read()?);
            if !restoring && tx.released.contains(&true) {
                return Err(Fault::Overridden);
            }

            let endpoint = destination.get(role);
            if tx.released[role.index()] || tx.expected.get(role) == endpoint {
                continue;
            }

            if restoring && let Err(error) = self.backend.check(endpoint) {
                failure.get_or_insert(error);
                continue;
            }

            // Write-ahead intent covers a crash before or after changing this role.
            tx.writing = Some((role, endpoint.to_owned()));
            if let Err(error) = self.store.save(tx) {
                tx.writing = None;
                return Err(error);
            }
            let result = self.backend.write(role, endpoint);
            let actual = self.backend.read()?;
            if result.is_ok() && actual.get(role) == endpoint {
                // Some Windows configurations move companion roles to the same endpoint.
                // A different endpoint is never attributed to this write.
                for companion in Role::ALL {
                    if companion != role
                        && !tx.released[companion.index()]
                        && actual.get(companion) == endpoint
                    {
                        tx.expected.set(companion, endpoint);
                    }
                }
            }
            reconcile(tx, actual);
            if !restoring && tx.released.contains(&true) {
                return Err(Fault::Overridden);
            }
            let result = result.and_then(|()| {
                if tx.released[role.index()] || tx.expected.get(role) == endpoint {
                    Ok(())
                } else {
                    Err(Fault::Audio)
                }
            });
            if let Err(error) = result {
                if !restoring {
                    return Err(error);
                }
                failure.get_or_insert(error);
            }
        }
        self.store.save(tx)?;
        let pending = Role::ALL.into_iter().any(|role| {
            !tx.released[role.index()] && tx.expected.get(role) != destination.get(role)
        });
        if pending {
            Err(failure.unwrap_or(Fault::Audio))
        } else {
            Ok(())
        }
    }
}

fn reconcile(tx: &mut Journal, actual: Route) {
    for role in Role::ALL {
        let observed = actual.get(role);
        if tx.released[role.index()] || observed == tx.expected.get(role) {
            continue;
        }
        if tx
            .writing
            .as_ref()
            .is_some_and(|(writing, endpoint)| *writing == role && endpoint == observed)
        {
            tx.expected.set(role, observed);
        } else {
            tx.released[role.index()] = true;
        }
    }
    tx.writing = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    fn route(ids: [&str; 3]) -> Route {
        Route(ids.map(str::to_owned))
    }

    #[derive(Default)]
    struct Disk {
        journal: Option<Journal>,
        reject: bool,
    }

    impl Store for Rc<RefCell<Disk>> {
        fn save(&mut self, entry: &Journal) -> Result<(), Fault> {
            let mut disk = self.borrow_mut();
            if disk.reject {
                return Err(Fault::Storage);
            }
            disk.journal = Some(entry.clone());
            Ok(())
        }
        fn remove(&mut self) -> Result<(), Fault> {
            self.borrow_mut().journal = None;
            Ok(())
        }
    }

    struct Audio {
        actual: Route,
        writes: usize,
        fail_on: Option<Role>,
        coupled_music_roles: bool,
        missing: Option<String>,
        disk: Rc<RefCell<Disk>>,
    }

    impl Backend for Audio {
        fn read(&mut self) -> Result<Route, Fault> {
            Ok(self.actual.clone())
        }
        fn check(&mut self, endpoint: &str) -> Result<(), Fault> {
            if self.missing.as_deref() == Some(endpoint) {
                return Err(Fault::Unavailable);
            }
            Ok(())
        }
        fn write(&mut self, role: Role, endpoint: &str) -> Result<(), Fault> {
            let disk = self.disk.borrow();
            assert!(
                disk.journal
                    .as_ref()
                    .unwrap()
                    .writing
                    .as_ref()
                    .is_some_and(|(r, id)| *r == role && id == endpoint)
            );
            self.writes += 1;
            if self.fail_on == Some(role) {
                self.fail_on = None;
                return Err(Fault::Audio);
            }
            self.actual.set(role, endpoint);
            if self.coupled_music_roles && matches!(role, Role::Console | Role::Multimedia) {
                self.actual.set(Role::Console, endpoint);
                self.actual.set(Role::Multimedia, endpoint);
            }
            Ok(())
        }
    }

    fn router() -> Router<Audio, Rc<RefCell<Disk>>> {
        let disk = Rc::new(RefCell::new(Disk::default()));
        let audio = Audio {
            actual: route(["desk", "amp", "speaker"]),
            writes: 0,
            fail_on: None,
            coupled_music_roles: false,
            missing: None,
            disk: disk.clone(),
        };
        Router::new(audio, disk, None)
    }

    #[test]
    fn restores_each_role_to_its_own_endpoint() {
        let mut router = router();
        router.switch("headset").unwrap();
        assert_eq!(router.backend.actual, Route::target("headset"));
        router.restore().unwrap();
        assert_eq!(router.backend.actual, route(["desk", "amp", "speaker"]));
        assert!(!router.pending());
    }

    #[test]
    fn preserves_the_manually_changed_role_and_restores_the_others() {
        let mut router = router();
        router.switch("headset").unwrap();
        router.backend.actual.set(Role::Multimedia, "monitor");
        assert_eq!(router.restore(), Err(Fault::Overridden));
        assert_eq!(router.backend.actual, route(["desk", "monitor", "speaker"]));
        assert_eq!(router.backend.writes, 5);
        assert!(!router.pending());
    }

    #[test]
    fn handles_two_roles_that_windows_moves_together() {
        let mut router = router();
        router.backend.actual = route(["desk", "desk", "speaker"]);
        router.backend.coupled_music_roles = true;
        router.switch("headset").unwrap();
        assert_eq!(router.backend.actual, Route::target("headset"));
        router.restore().unwrap();
        assert_eq!(router.backend.actual, route(["desk", "desk", "speaker"]));
        assert_eq!(router.backend.writes, 4);
        assert!(!router.pending());
    }

    #[test]
    fn rolls_back_an_incomplete_switch_and_respects_write_ahead_intent() {
        let mut router = router();
        router.backend.fail_on = Some(Role::Communications);
        assert_eq!(router.switch("headset"), Err(Fault::Audio));
        assert_eq!(router.backend.actual, route(["desk", "amp", "speaker"]));
        assert!(!router.pending());
    }

    #[test]
    fn can_recover_a_role_changed_just_before_a_crash() {
        let mut router = router();
        let previous = router.backend.actual.clone();
        router.backend.actual.set(Role::Console, "headset");
        router.journal = Some(Journal {
            expected: previous.clone(),
            previous: previous.clone(),
            writing: Some((Role::Console, "headset".into())),
            released: [false; 3],
        });
        router.restore().unwrap();
        assert_eq!(router.backend.actual, previous);
        assert!(!router.pending());
    }

    #[test]
    fn does_not_switch_without_a_journal_and_retains_unrestorable_routes() {
        let mut router = router();
        router.store.borrow_mut().reject = true;
        assert_eq!(router.switch("headset"), Err(Fault::Storage));
        assert_eq!(router.backend.writes, 0);
        router.store.borrow_mut().reject = false;
        router.switch("headset").unwrap();
        router.backend.missing = Some("desk".into());
        assert_eq!(router.restore(), Err(Fault::Unavailable));
        assert_eq!(router.backend.actual, route(["headset", "amp", "speaker"]));
        assert!(router.pending());
        router.backend.missing = None;
        router.restore().unwrap();
        assert_eq!(router.backend.actual, route(["desk", "amp", "speaker"]));
        assert!(!router.pending());
    }
}
