//! The status screen: every task on this machine, read-only.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

pub mod facts;
mod input;
mod keys;
mod limited;
pub mod places;
pub mod plain;
pub mod rows;
pub mod screen;
pub mod view;

use facts::Facts;
pub(crate) use limited::Limited;
use places::{Known, Place};

/// How many folders are read, or repositories asked, at the same time.
const AT_ONCE: usize = 4;

/// Reads every known folder with `read`, each on its own thread. A folder that gives no answer
/// within `limit` keeps what `reads` has of it, with [`facts::NO_ANSWER`] as a problem. A folder
/// that vibe knows only because it runs there counts only with a task; the problems of one that
/// does not count are kept.
pub(crate) fn gather(
    known: &Known,
    reads: &Limited<Facts>,
    read: impl Fn(&Place) -> Facts + Clone + Send + 'static,
    limit: Duration,
) -> (Vec<Facts>, Vec<String>) {
    let pending: Vec<_> = (known.places.iter())
        .map(|place| {
            let (own, read) = (place.clone(), read.clone());
            (!known.is_silent(&place.path)).then(|| reads.start(&place.path, move || read(&own)))
        })
        .collect();
    let mut found: Vec<Facts> = (known.places.iter().zip(pending))
        .map(|(place, pending)| {
            let (last, answered) = match pending {
                Some(pending) => pending.wait(limit),
                None => (reads.last(&place.path), false),
            };
            let answered = answered && last.is_some();
            let mut facts = last.unwrap_or_else(|| Facts::unread(place));
            facts.place = place.clone();
            if !answered {
                facts.problems.push(facts::NO_ANSWER.to_string());
            }
            facts
        })
        .collect();
    let mut problems = known.problems.clone();
    found.retain(|facts| {
        let counts = !rows::is_idle(facts) || !known.is_visited(&facts.place.path);
        if !counts {
            problems.extend(facts.problems.iter().cloned());
        }
        counts
    });
    (found, problems)
}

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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;
    use std::time::Instant;

    use super::places::Kind;
    use super::*;

    fn folder(name: &str) -> Place {
        Place {
            path: PathBuf::from("/nowhere").join(name),
            kind: Kind::Checkout,
            group: name.to_string(),
            global_first: false,
        }
    }

    #[test]
    fn a_folder_that_does_not_answer_keeps_its_facts_and_is_not_read_twice() {
        let mut known = Known::default();
        known.places = vec![folder("quick"), folder("slow")];
        let slow = Arc::new(AtomicUsize::new(0));
        let reads_of_slow = Arc::new(AtomicUsize::new(0));
        let (delay, count) = (slow.clone(), reads_of_slow.clone());
        let read = move |place: &Place| {
            if place.group == "slow" {
                count.fetch_add(1, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(delay.load(Ordering::SeqCst) as u64));
            }
            Facts {
                state: "quick.fix".to_string(),
                ..Facts::unread(place)
            }
        };
        let reads = Limited::new();
        let limit = Duration::from_millis(200);
        let answered = |found: &[Facts]| -> Vec<(String, bool)> {
            (found.iter())
                .map(|f| (f.state.clone(), f.problems.is_empty()))
                .collect()
        };
        let fix = |ok| ("quick.fix".to_string(), ok);

        slow.store(3_000, Ordering::SeqCst);
        let start = Instant::now();
        let (first, _) = gather(&known, &reads, read.clone(), limit);
        assert!(start.elapsed() < Duration::from_secs(1));
        assert_eq!(
            answered(&first),
            [fix(true), ("unknown".to_string(), false)]
        );
        assert_eq!(first[1].problems, ["the folder does not answer"]);
        let start = Instant::now();
        gather(&known, &reads, read.clone(), limit);
        assert!(
            start.elapsed() < limit,
            "a hung folder is not waited for again"
        );
        assert_eq!(reads_of_slow.load(Ordering::SeqCst), 1);

        thread::sleep(Duration::from_secs(3));
        slow.store(0, Ordering::SeqCst);
        let (again, _) = gather(&known, &reads, read.clone(), limit);
        assert_eq!(answered(&again), [fix(true), fix(true)]);
        slow.store(3_000, Ordering::SeqCst);
        let (kept, _) = gather(&known, &reads, read, limit);
        assert_eq!(answered(&kept), [fix(true), fix(false)]);
    }
}
