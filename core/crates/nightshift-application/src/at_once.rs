//! Asks the same of several things at once, where each answer is mostly a wait: for files, for Git,
//! for another program.

use std::sync::atomic::{AtomicUsize, Ordering};

/// The most that are asked at the same time.
const MOST: usize = 8;

/// What `ask` says of each of `things`, in their order.
///
/// # Panics
/// `ask` does.
pub fn each<T: Sync, A: Send>(things: &[T], ask: impl Fn(&T) -> A + Sync) -> Vec<A> {
    let next = AtomicUsize::new(0);
    let answer_the_next = || {
        let mut mine = Vec::new();
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(thing) = things.get(at) else {
                return mine;
            };
            mine.push((at, ask(thing)));
        }
    };
    let mut answers: Vec<(usize, A)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..MOST.min(things.len()))
            .map(|_| scope.spawn(answer_the_next))
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("no question panics"))
            .collect()
    });
    answers.sort_by_key(|(at, _)| *at);
    answers.into_iter().map(|(_, answer)| answer).collect()
}
