//! Deterministic simulation engine for infrastructure control loops.
//!
//! chronoloop runs a control loop on one thread, in virtual time, over a simulated network. A run
//! is decided by its seed and its fault schedule: the same two give the same run, byte for byte.
//! A failure can therefore be repeated, looked at step by step, and cut down to its cause.
//!
//! The [guide](https://ngaddam369.github.io/chronoloop/) explains the ideas, has a tutorial, and
//! shows how to
//! [use a system of your own](https://ngaddam369.github.io/chronoloop/library.html).
//!
//! # Example
//!
//! A coordinator asks five replicas for acknowledgements and needs three. This schedule cuts it off
//! from three of them in its third round, and adds an outage that has nothing to do with it.
//! Shrinking takes that one out, and narrows the rest to the instant that matters:
//!
//! ```
//! use chronoloop::fault::FaultSchedule;
//! use chronoloop::shrink::shrink;
//! use chronoloop::systems::System;
//!
//! let seed = 7;
//! let faults: FaultSchedule = "chronoloop faults\n\
//!     partition on node 4 -> node 5 from 0.000000000s until forever\n\
//!     partition on node 0 -> node 1 from 15.000000000s until 20.000000000s\n\
//!     partition on node 0 -> node 2 from 15.000000000s until 20.000000000s\n\
//!     partition on node 0 -> node 3 from 15.000000000s until 20.000000000s\n"
//!     .parse()?;
//!
//! let reduced = shrink(&faults, |candidate| System::Quorum.run(seed, candidate))?
//!     .ok_or("the run held up, so there is nothing to shrink")?;
//!
//! assert_eq!(
//!     reduced.outcome().to_string(),
//!     "failed at step 14: round 3 lost quorum"
//! );
//! assert_eq!(
//!     reduced.schedule().to_string(),
//!     "chronoloop faults\n\
//!      partition on node 0 -> node 1 from 15.000000000s until 15.000000001s\n\
//!      partition on node 0 -> node 2 from 15.000000000s until 15.000000001s\n\
//!      partition on node 0 -> node 3 from 15.000000000s until 15.000000001s\n"
//! );
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Where things are
//!
//! | To | Use |
//! |---|---|
//! | Run tasks in virtual time | [`Executor`], [`VirtualClock`], [`EventQueue`] |
//! | Write code that can be simulated | the traits [`Clock`], [`Rng`] and [`Network`] |
//! | Simulate a network and its faults | [`VirtualNetwork`], [`FaultSchedule`] |
//! | Draw random values from a seed | [`SeededRng`] |
//! | Describe and keep states | [`World`], [`Snapshot`], [`StateStore`] |
//! | Record a run | [`Trace`], or [`Recording`] for messages alone |
//! | Look at a run | [`diff::list`], [`diff::diff`], [`fork::fork`] |
//! | Judge a run | [`Invariant`], [`invariant::check`], [`Outcome`] |
//! | Find and shrink failures | [`sweep::sweep`], [`shrink::shrink`], [`Repro`] |
//! | See complete systems | [`systems`] |
//!
//! # Limits
//!
//! chronoloop samples seeds. It does **not** prove the absence of bugs; that is model checking's
//! job. Existing `tokio` code does not run unmodified, and [`Network`] can be implemented only by
//! the simulated network. The guide has the
//! [full list](https://ngaddam369.github.io/chronoloop/design.html#limitations), and a
//! [comparison](https://ngaddam369.github.io/chronoloop/comparison.html) with madsim, turmoil,
//! shuttle and loom.
//!
//! [`Clock`]: clock::Clock
//! [`EventQueue`]: event::EventQueue
//! [`Executor`]: executor::Executor
//! [`FaultSchedule`]: fault::FaultSchedule
//! [`Invariant`]: invariant::Invariant
//! [`Network`]: net::Network
//! [`Outcome`]: outcome::Outcome
//! [`Recording`]: history::Recording
//! [`Repro`]: repro::Repro
//! [`Rng`]: rng::Rng
//! [`SeededRng`]: rng::SeededRng
//! [`Snapshot`]: world::Snapshot
//! [`StateStore`]: store::StateStore
//! [`Trace`]: trace::Trace
//! [`VirtualClock`]: clock::VirtualClock
//! [`VirtualNetwork`]: net::VirtualNetwork
//! [`World`]: world::World

pub mod clock;
pub mod diff;
mod digits;
pub mod event;
pub mod executor;
pub mod fault;
pub mod fork;
pub mod history;
pub mod invariant;
pub mod net;
pub mod outcome;
pub mod repro;
pub mod rng;
pub mod shrink;
pub mod store;
pub mod sweep;
pub mod systems;
pub mod trace;
pub mod world;
