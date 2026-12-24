//! Waiting costs no real time, and a seed decides every delay.
//!
//! Run it with `cargo run --example virtual_time`.

use core::time::Duration;

use chronoloop::clock::Clock;
use chronoloop::executor::{Executor, ExecutorError};
use chronoloop::rng::{Rng, SeededRng};

// ANCHOR: run
/// Two tasks each wait for a delay drawn from the seed, then say when they woke.
fn run(seed: u64) -> Result<(), ExecutorError> {
    let mut executor = Executor::new();
    let mut seeds = SeededRng::from_seed(seed);

    for name in ["first", "second"] {
        let clock = executor.handle();
        // Each task gets a generator of its own, seeded from the run's.
        let mut rng = SeededRng::from_seed(seeds.next_u64());
        executor.spawn(async move {
            let day = Duration::from_hours(24);
            clock.sleep(rng.duration_in(Duration::ZERO..=day)).await;
            println!("  {name} task woke at {}", clock.now());
        });
    }

    executor.run()
}

fn main() -> Result<(), ExecutorError> {
    for seed in [7, 7, 8] {
        println!("seed {seed}");
        run(seed)?;
    }
    Ok(())
}
// ANCHOR_END: run
