//! Limits how many containers run at once, however many branches and images there are.

use crate::git::CommitId;
use crate::stop::StopFlag;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

/// How often a waiting thread looks at the stop flag.
const STOP_CHECK_INTERVAL: Duration = Duration::from_millis(50);

/// One slot is one container.
pub struct Slots {
    free: Mutex<usize>,
    released: Condvar,
}

pub struct Slot<'a>(&'a Slots);

impl Slots {
    pub fn new(count: usize) -> Self {
        Self { free: Mutex::new(count), released: Condvar::new() }
    }

    /// Waits for a slot. `None` if the program is stopped meanwhile.
    pub fn take(&self, stop: &StopFlag) -> Option<Slot<'_>> {
        let mut free = wait_while(&self.free, &self.released, stop, |free| *free == 0)?;
        *free -= 1;
        Some(Slot(self))
    }

    /// Never waits, so a holder of one slot can ask for more without blocking others.
    pub fn try_take(&self) -> Option<Slot<'_>> {
        let mut free = lock(&self.free);
        *free = free.checked_sub(1)?;
        Some(Slot(self))
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *lock(&self.0.free) += 1;
        self.0.released.notify_one();
    }
}

/// Keeps two branches from testing the same commit at the same time.
#[derive(Default)]
pub struct Claims {
    claimed: Mutex<Vec<CommitId>>,
    released: Condvar,
}

pub struct Claim<'a> {
    claims: &'a Claims,
    commit: CommitId,
}

impl Claims {
    /// Waits until nobody else holds the commit. `None` if the program is stopped meanwhile.
    pub fn claim(&self, commit: &CommitId, stop: &StopFlag) -> Option<Claim<'_>> {
        let mut claimed =
            wait_while(&self.claimed, &self.released, stop, |claimed| claimed.contains(commit))?;
        claimed.push(commit.clone());
        Some(Claim { claims: self, commit: commit.clone() })
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        lock(&self.claims.claimed).retain(|commit| *commit != self.commit);
        self.claims.released.notify_all();
    }
}

fn wait_while<'a, T>(
    mutex: &'a Mutex<T>,
    changed: &Condvar,
    stop: &StopFlag,
    is_blocked: impl Fn(&T) -> bool,
) -> Option<MutexGuard<'a, T>> {
    let mut state = lock(mutex);
    while is_blocked(&state) && !stop.is_raised() {
        state = changed.wait_timeout(state, STOP_CHECK_INTERVAL).unwrap_or_else(PoisonError::into_inner).0;
    }
    (!stop.is_raised()).then_some(state)
}

/// The guarded values are valid after every single operation, also if a thread panicked.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Like `items.map(action)`, on up to `workers` threads. Items are started in order.
pub fn map<T: Send, U: Send>(items: Vec<T>, workers: usize, action: impl Fn(T) -> U + Sync) -> Vec<U> {
    let threads = workers.min(items.len());
    let queue = Mutex::new(items.into_iter().enumerate());
    let work = || {
        let mut done = Vec::new();
        loop {
            let next = lock(&queue).next();
            let Some((position, item)) = next else { return done };
            done.push((position, action(item)));
        }
    };
    let mut results: Vec<(usize, U)> = thread::scope(|scope| {
        let handles: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        handles.into_iter().flat_map(|handle| handle.join().expect("a worker does not panic")).collect()
    });
    results.sort_by_key(|(position, _)| *position);
    results.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests;
