/*
 * Copyright 2025 Stéphane Berruer
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
//! Verrous de l'application : aucune attente ne peut être infinie.
//!
//! `Mutex` et `RwLock` remplacent ceux de `std::sync` avec la même interface
//! (`lock().unwrap()` reste valide), et trois garanties :
//!
//! - **Jamais empoisonnés.** Une panique sous verrou libère le verrou et laisse
//!   la donnée accessible, au lieu de la rendre inutilisable pour toujours.
//! - **Détenteur connu.** Chaque prise mémorise son emplacement dans le code et
//!   son heure, pour qu'une attente anormale désigne le responsable.
//! - **Attente bornée.** Au-delà de [`WARN_AFTER`], l'attente est journalisée
//!   avec le détenteur. Au-delà de [`ABANDON_AFTER`], l'opération qui attend est
//!   abandonnée par une panique : le déroulement de sa pile libère les verrous
//!   qu'elle tient, ce qui rompt un éventuel interblocage.

use std::fmt;
use std::ops::{Deref, DerefMut};
use std::panic::Location;
use std::sync::atomic::{AtomicPtr, AtomicU64, Ordering};
use std::sync::{LockResult, OnceLock, TryLockError, TryLockResult};
use std::time::{Duration, Instant};

/// Attente au-delà de laquelle le détenteur du verrou est journalisé.
pub(crate) const WARN_AFTER: Duration = Duration::from_secs(5);
/// Attente au-delà de laquelle l'opération qui attend est abandonnée.
pub(crate) const ABANDON_AFTER: Duration = Duration::from_secs(30);

/// Préfixe des messages d'abandon : `run_guarded` reconnaît ces paniques.
pub(crate) const ABANDON_MESSAGE: &str = "[VERROU] Opération abandonnée";

fn elapsed_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Dernière prise exclusive d'un verrou : emplacement et heure.
struct Holder {
    location: AtomicPtr<Location<'static>>,
    /// Millisecondes depuis le démarrage, plus un ; zéro si le verrou est libre.
    since: AtomicU64,
}

impl Holder {
    const fn new() -> Self {
        Self {
            location: AtomicPtr::new(std::ptr::null_mut()),
            since: AtomicU64::new(0),
        }
    }

    fn set(&self, location: &'static Location<'static>) {
        self.location
            .store(location as *const Location<'static> as *mut _, Ordering::Relaxed);
        self.since.store(elapsed_ms() + 1, Ordering::Relaxed);
    }

    fn clear(&self) {
        self.since.store(0, Ordering::Relaxed);
    }

    fn describe(&self) -> String {
        let since = self.since.load(Ordering::Relaxed);
        let location = self.location.load(Ordering::Relaxed);
        if since == 0 || location.is_null() {
            return "un lecteur ou un détenteur inconnu".into();
        }
        // SAFETY: le pointeur provient toujours d'une `&'static Location`.
        let location = unsafe { &*location };
        let held = elapsed_ms().saturating_sub(since - 1) as f64 / 1000.0;
        format!("{location} depuis {held:.1} s")
    }
}

/// Attend un verrou en journalisant puis en abandonnant au-delà des seuils.
fn wait<G>(
    caller: &Location<'static>,
    holder: &Holder,
    warn_after: Duration,
    abandon_after: Duration,
    mut acquire: impl FnMut(Duration) -> Option<G>,
) -> G {
    let start = Instant::now();
    if let Some(guard) = acquire(warn_after) {
        return guard;
    }
    eprintln!(
        "[VERROU] {caller} attend depuis {:.1} s un verrou tenu par {}",
        start.elapsed().as_secs_f64(),
        holder.describe()
    );
    if let Some(guard) = acquire(abandon_after.saturating_sub(start.elapsed())) {
        eprintln!(
            "[VERROU] {caller} a obtenu le verrou après {:.1} s",
            start.elapsed().as_secs_f64()
        );
        return guard;
    }
    panic!(
        "{ABANDON_MESSAGE} : {caller} attend depuis {:.1} s un verrou tenu par {}",
        start.elapsed().as_secs_f64(),
        holder.describe()
    );
}

// ---------------------------------------------------------------------------
// Mutex
// ---------------------------------------------------------------------------

pub struct Mutex<T: ?Sized> {
    holder: Holder,
    inner: parking_lot::Mutex<T>,
}

pub struct MutexGuard<'a, T: ?Sized> {
    holder: &'a Holder,
    guard: parking_lot::MutexGuard<'a, T>,
}

impl<T> Mutex<T> {
    pub const fn new(value: T) -> Self {
        Self {
            holder: Holder::new(),
            inner: parking_lot::const_mutex(value),
        }
    }

    pub fn into_inner(self) -> LockResult<T> {
        Ok(self.inner.into_inner())
    }
}

impl<T: ?Sized> Mutex<T> {
    #[track_caller]
    pub fn lock(&self) -> LockResult<MutexGuard<'_, T>> {
        Ok(self.lock_within(Location::caller(), WARN_AFTER, ABANDON_AFTER))
    }

    fn lock_within(
        &self,
        caller: &'static Location<'static>,
        warn_after: Duration,
        abandon_after: Duration,
    ) -> MutexGuard<'_, T> {
        let guard = match self.inner.try_lock() {
            Some(guard) => guard,
            None => wait(caller, &self.holder, warn_after, abandon_after, |timeout| {
                self.inner.try_lock_for(timeout)
            }),
        };
        self.holder.set(caller);
        MutexGuard { holder: &self.holder, guard }
    }

    #[track_caller]
    pub fn try_lock(&self) -> TryLockResult<MutexGuard<'_, T>> {
        let guard = self.inner.try_lock().ok_or(TryLockError::WouldBlock)?;
        self.holder.set(Location::caller());
        Ok(MutexGuard { holder: &self.holder, guard })
    }

    pub fn get_mut(&mut self) -> LockResult<&mut T> {
        Ok(self.inner.get_mut())
    }

    /// Toujours faux : ces verrous ne sont jamais empoisonnés.
    pub fn is_poisoned(&self) -> bool {
        false
    }
}

impl<T: Default> Default for Mutex<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T> From<T> for Mutex<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for Mutex<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.inner.try_lock() {
            Some(value) => f.debug_struct("Mutex").field("data", &&*value).finish(),
            None => f.write_str("Mutex { <verrouillé> }"),
        }
    }
}

impl<T: ?Sized> Deref for MutexGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<T: ?Sized> DerefMut for MutexGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.guard
    }
}

impl<T: ?Sized> Drop for MutexGuard<'_, T> {
    fn drop(&mut self) {
        // Exécuté avant la libération du verrou par le champ `guard`.
        self.holder.clear();
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for MutexGuard<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl<T: ?Sized + fmt::Display> fmt::Display for MutexGuard<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&**self, f)
    }
}

// ---------------------------------------------------------------------------
// RwLock
// ---------------------------------------------------------------------------

/// Seul l'écrivain est mémorisé : une attente d'écriture bloquée par des
/// lecteurs est signalée sans emplacement.
pub struct RwLock<T: ?Sized> {
    holder: Holder,
    inner: parking_lot::RwLock<T>,
}

pub struct RwLockReadGuard<'a, T: ?Sized> {
    guard: parking_lot::RwLockReadGuard<'a, T>,
}

pub struct RwLockWriteGuard<'a, T: ?Sized> {
    holder: &'a Holder,
    guard: parking_lot::RwLockWriteGuard<'a, T>,
}

impl<T> RwLock<T> {
    pub const fn new(value: T) -> Self {
        Self {
            holder: Holder::new(),
            inner: parking_lot::const_rwlock(value),
        }
    }

    #[allow(dead_code)]
    pub fn into_inner(self) -> LockResult<T> {
        Ok(self.inner.into_inner())
    }
}

// Interface complète de `std::sync::RwLock`, même si tout n'est pas encore utilisé.
#[allow(dead_code)]
impl<T: ?Sized> RwLock<T> {
    #[track_caller]
    pub fn read(&self) -> LockResult<RwLockReadGuard<'_, T>> {
        let guard = match self.inner.try_read() {
            Some(guard) => guard,
            None => wait(Location::caller(), &self.holder, WARN_AFTER, ABANDON_AFTER, |timeout| {
                self.inner.try_read_for(timeout)
            }),
        };
        Ok(RwLockReadGuard { guard })
    }

    #[track_caller]
    pub fn write(&self) -> LockResult<RwLockWriteGuard<'_, T>> {
        let caller = Location::caller();
        let guard = match self.inner.try_write() {
            Some(guard) => guard,
            None => wait(caller, &self.holder, WARN_AFTER, ABANDON_AFTER, |timeout| {
                self.inner.try_write_for(timeout)
            }),
        };
        self.holder.set(caller);
        Ok(RwLockWriteGuard { holder: &self.holder, guard })
    }

    pub fn try_read(&self) -> TryLockResult<RwLockReadGuard<'_, T>> {
        let guard = self.inner.try_read().ok_or(TryLockError::WouldBlock)?;
        Ok(RwLockReadGuard { guard })
    }

    #[track_caller]
    pub fn try_write(&self) -> TryLockResult<RwLockWriteGuard<'_, T>> {
        let guard = self.inner.try_write().ok_or(TryLockError::WouldBlock)?;
        self.holder.set(Location::caller());
        Ok(RwLockWriteGuard { holder: &self.holder, guard })
    }

    pub fn get_mut(&mut self) -> LockResult<&mut T> {
        Ok(self.inner.get_mut())
    }

    pub fn is_poisoned(&self) -> bool {
        false
    }
}

impl<T: Default> Default for RwLock<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for RwLock<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.inner.try_read() {
            Some(value) => f.debug_struct("RwLock").field("data", &&*value).finish(),
            None => f.write_str("RwLock { <verrouillé> }"),
        }
    }
}

impl<T: ?Sized> Deref for RwLockReadGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<T: ?Sized> Deref for RwLockWriteGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<T: ?Sized> DerefMut for RwLockWriteGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.guard
    }
}

impl<T: ?Sized> Drop for RwLockWriteGuard<'_, T> {
    fn drop(&mut self) {
        self.holder.clear();
    }
}

// ---------------------------------------------------------------------------
// Accès non bloquants
// ---------------------------------------------------------------------------

/// Le verrou est tenu par un autre fil d'exécution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Busy;

/// Prend le verrou sans attendre.
#[track_caller]
pub(crate) fn try_lock<T: ?Sized>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, Busy> {
    mutex.try_lock().map_err(|_| Busy)
}

/// Attend le verrou jusqu'à l'échéance, sans jamais bloquer au-delà.
#[track_caller]
pub(crate) fn lock_until<T: ?Sized>(
    mutex: &Mutex<T>,
    deadline: Instant,
) -> Result<MutexGuard<'_, T>, Busy> {
    let caller = Location::caller();
    let guard = match mutex.inner.try_lock() {
        Some(guard) => guard,
        None => mutex
            .inner
            .try_lock_until(deadline)
            .ok_or(Busy)?,
    };
    mutex.holder.set(caller);
    Ok(MutexGuard { holder: &mutex.holder, guard })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn try_lock_reports_busy_while_held() {
        let mutex = Mutex::new(1);
        let _guard = mutex.lock().unwrap();
        assert_eq!(try_lock(&mutex).err(), Some(Busy));
    }

    #[test]
    fn panic_under_lock_leaves_data_usable() {
        let mutex = Arc::new(Mutex::new(7));
        let panicking = Arc::clone(&mutex);
        let _ = std::thread::spawn(move || {
            let mut guard = panicking.lock().unwrap();
            *guard = 8;
            panic!("panique sous verrou");
        })
        .join();
        assert!(!mutex.is_poisoned());
        assert_eq!(*mutex.lock().unwrap(), 8);
    }

    #[test]
    fn lock_until_gives_up_at_deadline() {
        let mutex = Mutex::new(());
        let _guard = mutex.lock().unwrap();
        let deadline = Instant::now() + Duration::from_millis(20);
        assert_eq!(lock_until(&mutex, deadline).err(), Some(Busy));
        assert!(Instant::now() >= deadline);
    }

    #[test]
    fn holder_names_the_code_holding_the_lock() {
        let mutex = Mutex::new(());
        assert_eq!(mutex.holder.describe(), "un lecteur ou un détenteur inconnu");
        let guard = mutex.lock().unwrap();
        let line = line!() - 1;
        let description = mutex.holder.describe();
        assert!(
            description.contains(&format!("{}:{line}:", file!())),
            "{description}"
        );
        drop(guard);
        assert_eq!(mutex.holder.describe(), "un lecteur ou un détenteur inconnu");
    }

    #[test]
    fn deadlock_is_broken_by_abandoning_the_waiter() {
        // Deux fils prennent deux verrous dans l'ordre inverse : interblocage.
        let a = Arc::new(Mutex::new(0));
        let b = Arc::new(Mutex::new(0));
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let (a2, b2, barrier2) = (a.clone(), b.clone(), barrier.clone());
        let first = std::thread::spawn(move || {
            let _a = a2.lock().unwrap();
            barrier2.wait();
            let caller = Location::caller();
            // Ce fil abandonne vite : sa panique libère `a`.
            let _b = b2.lock_within(caller, Duration::from_millis(20), Duration::from_millis(100));
        });
        let _b = b.lock().unwrap();
        barrier.wait();
        let caller = Location::caller();
        let mut a = a.lock_within(caller, Duration::from_secs(5), Duration::from_secs(10));
        *a += 1;
        let error = first.join().unwrap_err();
        let message = error.downcast_ref::<String>().unwrap();
        assert!(message.starts_with(ABANDON_MESSAGE), "{message}");
        assert!(message.contains("lock.rs"), "le détenteur doit être nommé : {message}");
    }

    #[test]
    fn rwlock_never_poisons_and_allows_shared_reads() {
        let lock = Arc::new(RwLock::new(1));
        let writer = Arc::clone(&lock);
        let _ = std::thread::spawn(move || {
            let _guard = writer.write().unwrap();
            panic!("panique sous verrou");
        })
        .join();
        let first = lock.read().unwrap();
        let second = lock.read().unwrap();
        assert_eq!(*first + *second, 2);
        assert!(lock.try_write().is_err());
    }
}
