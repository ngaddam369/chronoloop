//! A wait that outlives the task that first polled it, taken up again after a run that stalled.
//!
//! `tests/sleep.rs` and `tests/network.rs` each hold one kind of wait to the same rule: whatever a
//! stalled run did with the timer behind it, the wait still completes, and at the instant it was
//! waiting for. What differs between them is the wait and nothing else, so the runs live here.
//!
//! Reached by `#[path]` rather than from `common/mod.rs`, for the reason `common/timeline.rs`
//! gives: a helper is compiled into every crate that declares it, and dead code there fails the
//! build.

use core::cell::RefCell;
use core::fmt::Debug;
use core::future::Future;
use core::task::{Context, Poll, Waker};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::Wake;

use chronoloop::clock::{Clock, VirtualTime};
use chronoloop::executor::{Executor, ExecutorError};

/// One waker that lives as long as the wait does, waking whichever task polled it last.
///
/// This is what lets the wait see the same waker from both tasks. The executor gives every task a
/// waker of its own, and a wait polled through a new one schedules a new timer whatever became of
/// the old.
#[derive(Default)]
struct Relay(Mutex<Option<Waker>>);

impl Wake for Relay {
    fn wake(self: Arc<Self>) {
        let last = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(waker) = last {
            waker.wake();
        }
    }
}

/// Polls `wait` once from a task that then finishes, runs until the simulation stalls, and has a
/// second task wait for it. Returns what the wait produced and the instant it did.
///
/// The stall is what the case turns on: it is the one way a run uses up the wait's timer, with
/// nobody left to hear it, and stops before the instant the timer was for. A run that ended in
/// success would have left the timer in the queue for the next one.
pub fn taken_up_after_a_stall<F>(executor: &mut Executor, wait: F) -> (F::Output, u64)
where
    F: Future + 'static,
    F::Output: Debug,
{
    let wait = Rc::new(RefCell::new(Box::pin(wait)));
    let relay = Arc::new(Relay::default());
    let waker = Waker::from(Arc::clone(&relay));
    let poll_wait = move |cx: &mut Context<'_>| {
        *relay.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(cx.waker().clone());
        wait.borrow_mut()
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
    };

    let first = poll_wait.clone();
    executor.spawn(core::future::poll_fn(move |cx| {
        assert!(first(cx).is_pending(), "the wait is for something ahead");
        Poll::Ready(())
    }));
    let parked = executor.spawn(core::future::pending::<()>()).id();
    let stalled = Err(ExecutorError::Stalled {
        pending: vec![parked],
    });
    assert_eq!(executor.run(), stalled);
    assert_eq!(executor.handle().now(), VirtualTime::ZERO);

    let produced = Rc::new(RefCell::new(None));
    let (clock, output) = (executor.handle(), Rc::clone(&produced));
    executor.spawn(async move {
        let taken = core::future::poll_fn(poll_wait).await;
        *output.borrow_mut() = Some((taken, clock.now().as_nanos()));
    });
    assert_eq!(executor.run(), stalled, "only the parked task is left");
    produced
        .take()
        .unwrap_or_else(|| panic!("the wait completed, or its task would be pending too"))
}
