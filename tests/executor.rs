//! Two tasks taking turns over the virtual clock, the shape a simulated system takes.

use core::cell::RefCell;
use core::task::Poll;
use std::rc::Rc;

use chronoloop::clock::{Clock, VirtualTime};
use chronoloop::executor::Executor;
use chronoloop::history::{Entry, Recorder};

mod common;

use common::{entry, finish};

const SECOND: u64 = 1_000_000_000;
const HOUR: u64 = 3600 * SECOND;
const ROUNDS: u32 = 3;

/// Runs the exchange and returns the history plus the instant the run ended at.
fn exchange() -> (Vec<Entry>, u64) {
    let mut executor = Executor::new();
    let recorder = Recorder::new();
    let mailbox: Rc<RefCell<Option<u32>>> = Rc::default();

    let sender = executor.handle();
    let sender_history = recorder.clone();
    let sender_mailbox = Rc::clone(&mailbox);
    executor.spawn(async move {
        for round in 0..ROUNDS {
            sender
                .sleep_until(VirtualTime::from_nanos(u64::from(round) * HOUR + SECOND))
                .await;
            *sender_mailbox.borrow_mut() = Some(round);
            sender_history.record(&sender, format!("sent {round}"));
        }
    });

    let receiver = executor.handle();
    let receiver_history = recorder.clone();
    let receiver_mailbox = Rc::clone(&mailbox);
    executor.spawn(async move {
        for round in 0..ROUNDS {
            receiver
                .sleep_until(VirtualTime::from_nanos(
                    u64::from(round) * HOUR + 2 * SECOND,
                ))
                .await;
            let entry = match receiver_mailbox.borrow_mut().take() {
                Some(message) => format!("received {message}"),
                None => "received nothing".to_owned(),
            };
            receiver_history.record(&receiver, entry);
        }
    });

    let ended_at = finish(&mut executor);
    (
        recorder.finish().expect("every message is one line"),
        ended_at,
    )
}

#[test]
fn two_tasks_exchange_messages_over_hours_of_virtual_time() {
    let (log, ended_at) = exchange();

    let want: Vec<Entry> = vec![
        entry(SECOND, "sent 0"),
        entry(2 * SECOND, "received 0"),
        entry(HOUR + SECOND, "sent 1"),
        entry(HOUR + 2 * SECOND, "received 1"),
        entry(2 * HOUR + SECOND, "sent 2"),
        entry(2 * HOUR + 2 * SECOND, "received 2"),
    ];
    assert_eq!(log, want);
    assert_eq!(ended_at, 2 * HOUR + 2 * SECOND);
}

#[test]
fn a_second_run_starts_where_the_first_one_ended() {
    // One executor run twice, with work spawned in between. The first run's work leaves a wake-up
    // behind it, between the end of that run and the end of the next; nothing in the second run is
    // waiting for it, so the second run's history and its end are its own.
    let mut executor = Executor::new();
    let recorder = Recorder::new();

    let clock = executor.handle();
    let history = recorder.clone();
    executor.spawn(async move {
        clock.sleep_until(VirtualTime::from_nanos(SECOND)).await;
        core::future::poll_fn(|cx| {
            clock.schedule_wake(VirtualTime::from_nanos(2 * SECOND), cx.waker().clone());
            Poll::Ready(())
        })
        .await;
        history.record(&clock, "first run");
    });
    assert_eq!(finish(&mut executor), SECOND);

    let clock = executor.handle();
    let history = recorder.clone();
    executor.spawn(async move {
        history.record(&clock, "second run began");
        clock.sleep_until(VirtualTime::from_nanos(HOUR)).await;
        history.record(&clock, "second run");
    });
    // And one that is over at once, so a run with nothing left to wait for ends where it began.
    assert_eq!(finish(&mut executor), HOUR);
    executor.spawn(async {});
    assert_eq!(finish(&mut executor), HOUR);

    assert_eq!(
        recorder.finish().expect("every message is one line"),
        [
            entry(SECOND, "first run"),
            entry(SECOND, "second run began"),
            entry(HOUR, "second run"),
        ]
    );
}

#[test]
fn a_second_run_that_stalls_stops_where_its_own_work_did() {
    // The one place a leftover wake-up could show from outside: nothing is polled after a stall,
    // so the clock says where the run got to and there is no later instant to hide it.
    let mut executor = Executor::new();
    let clock = executor.handle();
    executor.spawn(core::future::poll_fn(move |cx| {
        clock.schedule_wake(VirtualTime::from_nanos(HOUR), cx.waker().clone());
        Poll::Ready(())
    }));
    assert_eq!(finish(&mut executor), 0);

    let clock = executor.handle();
    executor.spawn(async move {
        clock.sleep_until(VirtualTime::from_nanos(SECOND)).await;
        core::future::pending::<()>().await;
    });

    assert!(executor.run().is_err(), "a task that never finishes stalls");
    assert_eq!(executor.handle().now().as_nanos(), SECOND);
}
