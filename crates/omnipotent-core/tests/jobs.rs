use omnipotent_core::jobs::Jobs;
use std::{
    future::{Future, pending},
    sync::Barrier,
    task::{Context, Poll, Waker},
    thread,
};

#[test]
fn bounded_admission_and_queued_cancellation() {
    assert!(Jobs::<0>::new().submit().is_none());
    let jobs = Jobs::<2>::new();
    let (a, stale) = jobs.submit().unwrap();
    let (b, next) = jobs.submit().unwrap();
    assert!(jobs.submit().is_none());
    drop(a);
    let (c, ticket) = jobs.submit().unwrap();
    assert_eq!(stale.id().slot, c.id().slot);
    assert_ne!(stale.id(), c.id());
    assert!(stale.start().is_none());
    drop(next);
    assert!(b.is_stopped());
    let worker = ticket.start().unwrap();
    assert!(!worker.token().is_cancelled());
    let reply = worker.finish(42).unwrap();
    let reply = b.accept(reply).unwrap_err();
    assert_eq!(c.accept(reply).ok(), Some(42));
}

#[test]
fn dropped_owner_cancels_but_does_not_reclaim_a_live_workspace() {
    let jobs = Jobs::<1>::new();
    let (request, ticket) = jobs.submit().unwrap();
    let worker = ticket.start().unwrap();
    let token = worker.token();
    assert!(!token.is_cancelled());
    drop(request);
    assert!(token.is_cancelled());
    assert!(jobs.submit().is_none());
    assert!(worker.finish(123).is_none());
    let (mut request, ticket) = jobs.submit().unwrap();
    request.cancel();
    request.cancel();
    assert!(request.is_stopped());
    assert!(ticket.start().is_none());
}

#[test]
fn finished_results_cannot_cross_generations_or_pool_boundaries() {
    let jobs = Jobs::<1>::new();
    let other = Jobs::<1>::new();
    let (mut first, ticket) = jobs.submit().unwrap();
    let reply = ticket.start().unwrap().finish(1).unwrap();
    let (foreign, ticket) = other.submit().unwrap();
    let own = ticket.start().unwrap().finish(2).unwrap();
    assert_eq!(foreign.id(), reply.id());
    let reply = foreign.accept(reply).unwrap_err();
    assert_eq!(foreign.accept(own).ok(), Some(2));
    first.cancel();
    let reply = first.accept(reply).unwrap_err();
    drop(first);
    let (second, ticket) = jobs.submit().unwrap();
    let own = ticket.start().unwrap().finish(3).unwrap();
    assert!(second.accept(reply).is_err());
    assert_eq!(second.accept(own).ok(), Some(3));
}

#[test]
fn cancellation_wait_rechecks_after_spurious_wakes_and_survives_future_drop() {
    let jobs = Jobs::<1>::new();
    let (request, ticket) = jobs.submit().unwrap();
    drop(request.cancel_and_wait(pending::<()>));
    assert!(ticket.start().is_none());
    let (request, ticket) = jobs.submit().unwrap();
    let worker = ticket.start().unwrap();
    let mut cx = Context::from_waker(Waker::noop());
    let mut wait = Box::pin(request.cancel_and_wait(pending::<()>));
    assert_eq!(wait.as_mut().poll(&mut cx), Poll::Pending);
    drop(wait);
    assert!(worker.token().is_cancelled());
    assert!(jobs.submit().is_none());
    drop(worker);
    let (request, ticket) = jobs.submit().unwrap();
    let mut worker = ticket.start();
    let mut count = 0;
    let mut wait = Box::pin(request.cancel_and_wait(async || {
        count += 1;
        if count == 2 {
            drop(worker.take());
        }
    }));
    assert_eq!(wait.as_mut().poll(&mut cx), Poll::Ready(()));
    drop(wait);
    assert_eq!(count, 2);
    assert!(jobs.submit().is_some());
}

#[test]
fn cross_thread_drop_is_observed_before_cleanup() {
    let jobs = Jobs::<1>::new();
    let (request, ticket) = jobs.submit().unwrap();
    let started = Barrier::new(2);
    let cancelled = Barrier::new(2);
    let release = Barrier::new(2);
    thread::scope(|s| {
        s.spawn(|| {
            let worker = ticket.start().unwrap();
            started.wait();
            cancelled.wait();
            assert!(worker.token().is_cancelled());
            assert!(jobs.submit().is_none());
            release.wait();
            assert!(worker.finish(()).is_none());
        });
        started.wait();
        drop(request);
        assert!(jobs.submit().is_none());
        cancelled.wait();
        release.wait();
    });
    assert!(jobs.submit().is_some());
}

#[test]
fn racing_release_and_finish_never_poison_the_next_job() {
    let jobs = Jobs::<1>::new();
    let race = Barrier::new(2);
    for _ in 0..64 {
        let (request, ticket) = jobs.submit().unwrap();
        let worker = ticket.start().unwrap();
        let late = thread::scope(|s| {
            let t = s.spawn(|| {
                race.wait();
                worker.finish(1)
            });
            race.wait();
            drop(request);
            t.join().unwrap()
        });
        let (next, ticket) = jobs.submit().unwrap();
        let own = ticket.start().unwrap().finish(2).unwrap();
        if let Some(late) = late {
            assert!(next.accept(late).is_err());
        }
        assert_eq!(next.accept(own).ok(), Some(2));
    }
}
