//! A control loop that is not part of chronoloop, run, judged, swept, shrunk and saved.
//!
//! A controller keeps three replicas of a web server running by asking an API server to start the
//! ones that are missing. Its first version has a bug, and a sweep finds it.
//!
//! Run it with `cargo run --example own_system`.

use core::cell::RefCell;
use core::fmt;
use core::num::{NonZeroU64, NonZeroUsize};
use core::str::FromStr;
use core::time::Duration;
use std::error::Error;
use std::rc::Rc;

use chronoloop::clock::{Clock, VirtualTime};
use chronoloop::diff::list;
use chronoloop::executor::Executor;
use chronoloop::fault::FaultSchedule;
use chronoloop::history::Entry;
use chronoloop::invariant::{self, Invariant};
use chronoloop::net::{Link, Network, NodeId, VirtualNetwork};
use chronoloop::outcome::{Outcome, Reason};
use chronoloop::repro::Repro;
use chronoloop::rng::{Rng, SeededRng};
use chronoloop::shrink::shrink;
use chronoloop::store::StateStore;
use chronoloop::sweep::sweep;
use chronoloop::systems::RunError;
use chronoloop::trace::{Step, Trace};
use chronoloop::world::{Name, Resource, Snapshot, Value, World};

/// How many replicas should be running.
const WANTED: u64 = 3;

/// How many times the controller wakes, and how long apart.
const PASSES: u32 = 4;
const PERIOD: Duration = Duration::from_secs(5);

/// How long the controller waits for an answer.
const PATIENCE: Duration = Duration::from_secs(1);

/// How long the server waits for a request before it stops.
const QUIET: Duration = Duration::from_secs(10);

// ANCHOR: messages
/// What travels between the controller and the API server.
#[derive(Debug, Clone, Copy)]
enum Message {
    /// How many replicas are running?
    Get,
    /// This many are.
    Running(u64),
    /// Start one more.
    Start,
}
// ANCHOR_END: messages

/// Which version of the controller to run.
#[derive(Debug, Clone, Copy)]
enum Version {
    /// Asks for what is missing once, and trusts that it happened.
    Trusting,
    /// Looks again on every pass.
    Looking,
}

// ANCHOR: name
/// How each version is named in a saved failure.
impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Trusting => "web-trusting",
            Self::Looking => "web-looking",
        })
    }
}

impl FromStr for Version {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "web-trusting" => Ok(Self::Trusting),
            "web-looking" => Ok(Self::Looking),
            _ => Err(format!("{text} is not a version of the controller")),
        }
    }
}
// ANCHOR_END: name

// ANCHOR: controller
/// The control loop under test.
async fn control<C, N>(clock: &C, api: &N, server: NodeId, version: Version)
where
    C: Clock,
    N: Network<Message = Message>,
{
    let mut asked = false;
    for pass in 0..PASSES {
        clock
            .sleep_until(VirtualTime::ZERO.saturating_add(PERIOD * pass))
            .await;
        if asked && matches!(version, Version::Trusting) {
            continue;
        }

        api.send(server, Message::Get);
        let Ok(answer) = clock.timeout(PATIENCE, api.recv()).await else {
            continue;
        };
        if let Message::Running(running) = answer.into_message() {
            for _ in running..WANTED {
                api.send(server, Message::Start);
            }
            asked = true;
        }
    }
}
// ANCHOR_END: controller

// ANCHOR: observe
/// What the server wrote down: when, what happened, and how many replicas were running after it.
type Log = Rc<RefCell<Vec<(VirtualTime, String, u64)>>>;

/// The API server: answers the controller, starts replicas, and records every change.
async fn serve<C, N>(clock: &C, api: &N, log: &Log)
where
    C: Clock,
    N: Network<Message = Message>,
{
    let mut running = 0;
    let record = |message: String, running| {
        log.borrow_mut().push((clock.now(), message, running));
    };
    record("nothing is running yet".to_owned(), running);

    while let Ok(request) = clock.timeout(QUIET, api.recv()).await {
        match request.message() {
            Message::Get => api.send(request.sender(), Message::Running(running)),
            Message::Start => {
                running += 1;
                record(format!("replica {running} started"), running);
            }
            Message::Running(_) => {}
        }
    }
}
// ANCHOR_END: observe

// ANCHOR: world
/// The state a step leaves behind, as the invariant and a comparison of two steps will read it.
fn world(running: u64) -> Result<World, RunError> {
    let web = Resource::new()
        .with_field(Name::new("wanted")?, Value::Count(WANTED))
        .with_field(Name::new("running")?, Value::Count(running));
    Ok(World::new().with_resource(Name::new("web")?, web))
}
// ANCHOR_END: world

// ANCHOR: run
/// Runs the whole system once, and returns its trace and every state the trace names.
fn run(
    version: Version,
    seed: u64,
    faults: &FaultSchedule,
) -> Result<(Trace, StateStore), RunError> {
    let mut executor = Executor::new();
    let mut seeds = SeededRng::from_seed(seed);

    let latency = Duration::from_millis(10)..=Duration::from_millis(300);
    let network = VirtualNetwork::new(executor.handle(), SeededRng::from_seed(seeds.next_u64()))
        .with_default_link(Link::new(latency));
    // Nodes are numbered in the order they are added: this is node 0, and the server is node 1.
    let controller = network.add_node();
    let server = network.add_node();
    let address = server.id();
    network.set_faults(faults.clone());

    let log = Log::default();
    let clock = executor.handle();
    let writing = Rc::clone(&log);
    executor.spawn(async move { serve(&clock, &server, &writing).await });
    let clock = executor.handle();
    executor.spawn(async move { control(&clock, &controller, address, version).await });
    executor.run()?;

    let mut store = StateStore::new();
    let mut steps = Vec::new();
    for (at, message, running) in log.take() {
        let state = store.insert(&world(running)?.snapshot());
        steps.push(Step::new(Entry::new(at, message)?, state));
    }
    Ok((Trace::new(seed, steps), store))
}
// ANCHOR_END: run

// ANCHOR: judge
/// Whether every replica that is wanted is running.
fn enough(world: &World) -> bool {
    let (Ok(web), Ok(wanted), Ok(running)) =
        (Name::new("web"), Name::new("wanted"), Name::new("running"))
    else {
        return false;
    };
    world
        .get(&web)
        .is_some_and(|web| web.get(&wanted) == web.get(&running))
}

/// Runs the system and says how it went.
fn judge(version: Version, seed: u64, faults: &FaultSchedule) -> Result<Outcome, RunError> {
    let (trace, store) = run(version, seed, faults)?;
    let promise = Invariant::liveness(
        Reason::new("replicas stayed missing")?,
        Duration::from_secs(8),
        enough,
    );
    let broken = invariant::check(&trace, &store, &[promise])?;
    Ok(broken
        .into_iter()
        .next()
        .map_or(Outcome::Pass, Outcome::from))
}
// ANCHOR_END: judge

// ANCHOR: reproduce
/// Runs again what a saved failure names, and shows the step it fails at.
fn reproduce(saved: &str) -> Result<(), Box<dyn Error>> {
    let repro: Repro<Version> = saved.parse()?;
    let (version, seed, faults) = (*repro.system(), repro.seed(), repro.faults());

    let outcome = judge(version, seed, faults)?;
    if !outcome.reproduces(repro.expected()) {
        println!("\nthe failure did not come back: {outcome}");
        return Ok(());
    }
    if let Outcome::Fail { step, .. } = outcome {
        let (trace, store) = run(version, seed, faults)?;
        let failed = trace.at(step).ok_or("the trace has the step it names")?;
        let world = store.get(failed.state()).ok_or("the state was kept")?;
        println!("\nstep {step}: {}\n{}", failed.event(), list(&world));
    }
    Ok(())
}
// ANCHOR_END: reproduce

// ANCHOR: main
fn main() -> Result<(), Box<dyn Error>> {
    let faults: FaultSchedule = "chronoloop faults\n\
         loss 1 in 2 on node 0 -> node 1 from 0.000000000s until 1.000000000s\n\
         partition on node 1 -> node 0 from 10.000000000s until 15.000000000s\n"
        .parse()?;
    let seeds = NonZeroU64::new(20).ok_or("twenty is not zero")?;
    let jobs = NonZeroUsize::new(4).ok_or("four is not zero")?;

    for version in [Version::Trusting, Version::Looking] {
        let survey = sweep(seeds, jobs, |seed| judge(version, seed, &faults))?;
        println!(
            "{version:?}: {} of {} seeds broke",
            survey.broke().len(),
            survey.swept()
        );
        let Some(first) = survey.broke().first() else {
            continue;
        };
        println!("{first}");

        let seed = first.seed();
        let reduced = shrink(&faults, |candidate| judge(version, seed, candidate))?
            .ok_or("the seed broke, so there is something to reduce")?;
        let (schedule, outcome) = (reduced.schedule().clone(), reduced.outcome().clone());
        let saved = Repro::new(version, seed, schedule, outcome)?.to_string();
        print!("\n{saved}");

        reproduce(&saved)?;
    }
    Ok(())
}
// ANCHOR_END: main
