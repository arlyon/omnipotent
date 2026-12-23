//! Bounded, cooperative cancellation for a single producer handle per job.
//!
//! Move the ticket into the work queue, not a reference to the request. The
//! worker must quiesce all work (including DMA) before finishing or dropping
//! its guard. The queue adapter owns notification and transport backpressure.
//! No destructor waits for another core or sends into a possibly full queue.
//!
//! ```
//! use omnipotent_core::jobs::Jobs;
//! let jobs = Jobs::<2>::new();
//! let (request, ticket) = jobs.submit().unwrap();
//! // On the worker, after taking a ticket from the queue:
//! let worker = ticket.start().unwrap();
//! let token = worker.token();
//! assert!(!token.is_cancelled());
//! drop(request); // e.g. the HTTP deadline expired on the other core
//! assert!(token.is_cancelled());
//! drop(worker); // after releasing the workspace, notify any waiter
//! ```
use crate::lifecycle::{
    COMPLETE, Event, FREE, RUNNING, STOPPED, generation, phase, reserve, transition,
};
use core::sync::atomic::{AtomicU32, Ordering};

/// Fixed storage, one atomic word per slot. No executor or heap required.
pub struct Jobs<const N: usize> {
    slots: [AtomicU32; N],
}

impl<const N: usize> Jobs<N> {
    pub const fn new() -> Self {
        Self {
            slots: [const { AtomicU32::new(FREE) }; N],
        }
    }

    /// Reserve an owner and one non-cloneable dispatch ticket. `None` means
    /// backpressure. Generation numbers never wrap: after 2^29 - 1 uses a
    /// slot is retired for the remaining lifetime of this pool.
    pub fn submit(&self) -> Option<(Request<'_>, Ticket<'_>)> {
        for (slot, word) in self.slots.iter().enumerate() {
            let mut old = word.load(Ordering::Acquire);
            while let Some(new) = reserve(old) {
                match word.compare_exchange_weak(old, new, Ordering::AcqRel, Ordering::Acquire) {
                    Ok(_) => {
                        let id = JobId {
                            slot,
                            generation: generation(new),
                        };
                        let key = Key { id, word };
                        return Some((Request(key), Ticket(key)));
                    }
                    Err(actual) => old = actual,
                }
            }
        }
        None
    }
}

impl<const N: usize> Default for Jobs<N> {
    fn default() -> Self {
        Self::new()
    }
}

/// Unique within a pool, not an authorization to update a slot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JobId {
    pub slot: usize,
    pub generation: u32,
}

#[derive(Clone, Copy)]
struct Key<'a> {
    id: JobId,
    word: &'a AtomicU32,
}

impl Key<'_> {
    fn is(self, state: u32) -> bool {
        let word = self.word.load(Ordering::Acquire);
        generation(word) == self.id.generation && phase(word) == state
    }

    // Compare generation and state together on every retry. Only the CAS
    // winner may act on a transition; stale tickets cannot touch a new job.
    fn apply(self, event: Event) -> Option<u32> {
        let mut old = self.word.load(Ordering::Acquire);
        loop {
            let new = transition(old, self.id.generation, event);
            if new == old {
                return None;
            }
            match self
                .word
                .compare_exchange_weak(old, new, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => return Some(phase(new)),
                Err(actual) => old = actual,
            }
        }
    }
}

/// Dropping this handle cancels outstanding work without blocking. The slot
/// remains unavailable until a running worker acknowledges termination.
#[must_use = "dropping the request cancels it"]
pub struct Request<'a>(Key<'a>);

impl Request<'_> {
    pub fn id(&self) -> JobId {
        self.0.id
    }

    /// Idempotent. Also revokes a finished reply not yet accepted by the owner.
    pub fn cancel(&mut self) {
        self.0.apply(Event::Cancel);
    }

    /// True when no worker can still start or be using the job's workspace.
    pub fn is_stopped(&self) -> bool {
        self.0.is(STOPPED) || self.0.is(COMPLETE)
    }

    /// Cancel and wait for acknowledgement. `wait` must deliver a latched
    /// notification after worker teardown (or a timer tick), not an edge
    /// that could be lost between the check and the await. Spurious wakes
    /// are fine. This consumes the owner, releasing its slot on return.
    /// Dropping even an unpolled wait future cancels without blocking.
    pub async fn cancel_and_wait(mut self, mut wait: impl AsyncFnMut()) {
        self.cancel();
        while !self.is_stopped() {
            wait().await;
        }
    }

    /// Only accept the matching pool, slot and generation. A rejected reply
    /// is returned intact so a dispatcher can route it to the correct owner.
    pub fn accept<'a, T>(&self, reply: Completion<'a, T>) -> Result<T, Completion<'a, T>> {
        if core::ptr::eq(self.0.word, reply.key.word)
            && self.id() == reply.id()
            && self.0.is(COMPLETE)
        {
            Ok(reply.value)
        } else {
            Err(reply)
        }
    }
}

impl Drop for Request<'_> {
    fn drop(&mut self) {
        self.0.apply(Event::Release);
    }
}

/// A queued job. Discarding a ticket before dispatch also stops the job.
#[must_use]
pub struct Ticket<'a>(Key<'a>);

impl<'a> Ticket<'a> {
    pub fn id(&self) -> JobId {
        self.0.id
    }

    /// Claim work exactly once, or skip it if the request went away.
    pub fn start(self) -> Option<Worker<'a>> {
        self.0.apply(Event::Start).map(|_| Worker { ticket: self })
    }
}

impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        self.0.apply(Event::Stop);
    }
}

/// Keep this guard alive through the last use of the workspace. Dropping
/// without finishing acknowledges an abort and cannot publish a result.
#[must_use]
pub struct Worker<'a> {
    ticket: Ticket<'a>,
}

impl<'a> Worker<'a> {
    pub fn token(&self) -> CancellationToken<'_> {
        CancellationToken(self.ticket.0)
    }

    /// Atomically finish or acknowledge cancellation. The result must own
    /// its data, not depend on reuse of the worker's scratch buffers.
    pub fn finish<T>(self, value: T) -> Option<Completion<'a, T>> {
        let key = self.ticket.0;
        if key.apply(Event::Finish) == Some(COMPLETE) {
            Some(Completion { key, value })
        } else {
            None
        }
    }
}

/// Cheap read-only checkpoint, borrowed from the running worker guard.
#[derive(Clone, Copy)]
pub struct CancellationToken<'a>(Key<'a>);

impl CancellationToken<'_> {
    #[must_use]
    pub fn is_cancelled(self) -> bool {
        !self.0.is(RUNNING)
    }
}

/// A sealed result. Only its live request can unwrap it.
#[must_use]
pub struct Completion<'a, T> {
    key: Key<'a>,
    value: T,
}

impl<T> Completion<'_, T> {
    pub fn id(&self) -> JobId {
        self.key.id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exhausted_slots_never_reissue_a_generation() {
        let jobs = Jobs::<2>::new();
        jobs.slots[0].store((u32::MAX / 8 - 1) * 8, Ordering::Relaxed);
        let (owner, stale) = jobs.submit().unwrap();
        assert_eq!(owner.id().generation, u32::MAX / 8);
        drop(owner);
        let (next, _) = jobs.submit().unwrap();
        assert_eq!(next.id().slot, 1);
        assert!(stale.start().is_none());
        assert!(jobs.submit().is_none());
    }

    #[test]
    fn every_order_of_owner_and_worker_events() {
        // Interleave cancel → drop with start → finish/abort, preserving
        // each side's ordering. Probe admission after every transition.
        for schedule in [3u8, 5, 6, 9, 10, 12] {
            for abort in [false, true] {
                let jobs = Jobs::<1>::new();
                let (owner, ticket) = jobs.submit().unwrap();
                let mut owner = Some(owner);
                let mut ticket = Some(ticket);
                let mut worker = None;
                let mut cancelled = false;
                for i in 0..4 {
                    if schedule & (1 << i) != 0 {
                        if cancelled {
                            drop(owner.take());
                        } else {
                            owner.as_mut().unwrap().cancel();
                            cancelled = true;
                        }
                    } else if let Some(ticket) = ticket.take() {
                        worker = ticket.start();
                        assert_eq!(worker.is_some(), !cancelled);
                    } else if let Some(active) = worker.take() {
                        assert_eq!(active.token().is_cancelled(), cancelled);
                        if abort {
                            drop(active);
                        } else {
                            assert_eq!(active.finish(()).is_some(), !cancelled);
                        }
                    }
                    assert_eq!(jobs.submit().is_some(), owner.is_none() && worker.is_none());
                }
                assert!(jobs.submit().is_some());
            }
        }
    }
}
