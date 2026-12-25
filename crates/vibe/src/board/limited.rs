//! Reads that a disk which does not answer, such as a dead mount, cannot hold up.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// Runs a job for a folder on a thread of its own, so that the caller can stop waiting for it.
/// While a job hangs, no second one starts for its folder, so threads cannot pile up.
pub(crate) struct Limited<T> {
    slots: Mutex<BTreeMap<PathBuf, Arc<Slot<T>>>>,
}

struct Slot<T> {
    state: Mutex<State<T>>,
    done: Condvar,
}

struct State<T> {
    /// When the job that runs now was started.
    since: Option<Instant>,
    /// The answer of the last job that ended.
    last: Option<T>,
}

/// The job of one folder, to wait for.
pub(crate) struct Pending<T>(Arc<Slot<T>>);

/// Marks the job as ended, also when it panics.
struct Ended<T>(Arc<Slot<T>>);

impl<T> Drop for Ended<T> {
    fn drop(&mut self) {
        let mut state = (self.0.state.lock()).unwrap_or_else(PoisonError::into_inner);
        state.since = None;
        self.0.done.notify_all();
    }
}

impl<T: Clone + Send + 'static> Limited<T> {
    pub const fn new() -> Self {
        Limited {
            slots: Mutex::new(BTreeMap::new()),
        }
    }

    fn slot(&self, folder: &Path) -> Arc<Slot<T>> {
        let mut slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
        let slot = slots.entry(folder.to_path_buf()).or_insert_with(|| {
            Arc::new(Slot {
                state: Mutex::new(State {
                    since: None,
                    last: None,
                }),
                done: Condvar::new(),
            })
        });
        Arc::clone(slot)
    }

    /// Starts `job` for `folder`, unless one still runs for it.
    pub fn start(&self, folder: &Path, job: impl FnOnce() -> T + Send + 'static) -> Pending<T> {
        let slot = self.slot(folder);
        let mut state = slot.state.lock().unwrap_or_else(PoisonError::into_inner);
        let idle = state.since.is_none();
        if idle {
            state.since = Some(Instant::now());
        }
        // Released first: a job that cannot start is dropped at once, and dropping it locks.
        drop(state);
        if idle {
            let ended = Ended(Arc::clone(&slot));
            // Without a thread the job ends here, without an answer.
            let _ = thread::Builder::new().spawn(move || {
                let answer = job();
                let mut state = (ended.0.state.lock()).unwrap_or_else(PoisonError::into_inner);
                state.last = Some(answer);
            });
        }
        Pending(slot)
    }

    /// The last answer for `folder`, without starting a job.
    pub fn last(&self, folder: &Path) -> Option<T> {
        let slot = self.slot(folder);
        let state = slot.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.last.clone()
    }
}

impl<T: Clone> Pending<T> {
    /// Waits until `limit` after the start of the job. The last answer, and whether no job is
    /// left running.
    pub fn wait(&self, limit: Duration) -> (Option<T>, bool) {
        let slot = &self.0;
        let mut state = slot.state.lock().unwrap_or_else(PoisonError::into_inner);
        while let Some(since) = state.since {
            let Some(left) = (since + limit).checked_duration_since(Instant::now()) else {
                break;
            };
            let waited = slot.done.wait_timeout(state, left);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        (state.last.clone(), state.since.is_none())
    }
}
