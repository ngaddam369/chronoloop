//! Shows the step a repro fails at: the world it left behind, and what changed to get there.
//!
//! Run it with `cargo run --example failing_step -- <repro file>`.

use std::error::Error;
use std::{env, fs};

use chronoloop::diff::{diff, list};
use chronoloop::outcome::Outcome;
use chronoloop::repro::Repro;
use chronoloop::systems::{System, quorum, reconciler};

fn main() -> Result<(), Box<dyn Error>> {
    let path = env::args()
        .nth(1)
        .ok_or("usage: failing_step <repro file>")?;
    let repro: Repro = fs::read_to_string(path)?.parse()?;

    // ANCHOR: step
    // A system's own `run` hands back the trace and the states, which `System::run` leaves out.
    let run = match repro.system() {
        System::Quorum => quorum::run,
        System::Reconciler => reconciler::run,
    };
    let (trace, store, outcome) = run(repro.seed(), repro.faults())?;

    println!("{outcome}");
    let Outcome::Fail { step, .. } = outcome else {
        return Ok(());
    };
    let failed = trace.at(step).ok_or("the trace has the step it names")?;
    println!("\nstep {step}: {}", failed.event());

    let world = store.get(failed.state()).ok_or("the state was kept")?;
    println!("\nthe world after it:\n{}", list(&world));

    if let Some(before) = step.checked_sub(1).and_then(|step| trace.at(step)) {
        let changes = diff(&store, before.state(), failed.state())?;
        println!("what the step changed:\n{changes}");
    }
    // ANCHOR_END: step
    Ok(())
}
