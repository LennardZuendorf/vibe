//! The status screen: every task on this machine, read-only.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

pub mod facts;
mod keys;
pub mod places;
pub mod plain;
pub mod rows;
pub mod view;

/// How many folders are read, or repositories asked, at the same time.
const AT_ONCE: usize = 4;

/// Runs `job` on every item, at most [`AT_ONCE`] at a time. The answers keep the order of `items`.
pub(crate) fn in_parallel<T: Sync, R: Send>(items: &[T], job: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(index) else {
                return done;
            };
            done.push((index, job(item)));
        }
    };
    // The calling thread works too, so every item is done even when no helper can start.
    let mut answers = thread::scope(|scope| {
        let helpers: Vec<_> = (1..AT_ONCE.min(items.len()))
            .filter_map(|_| thread::Builder::new().spawn_scoped(scope, work).ok())
            .collect();
        let mut all = work();
        for helper in helpers {
            match helper.join() {
                Ok(done) => all.extend(done),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        all
    });
    answers.sort_by_key(|(index, _)| *index);
    answers.into_iter().map(|(_, answer)| answer).collect()
}
