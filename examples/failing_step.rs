//! Shows the step a repro fails at: the world it left behind, and what changed to get there.
//!
//! `chronoloop explain` does this for the built-in systems. This is the same thing through the
//! library, which works for any system that hands back its trace and its states.
//!
//! Run it with `cargo run --example failing_step -- <repro file>`.

use std::error::Error;
use std::{env, fs};

use chronoloop::diff::{diff, list};
use chronoloop::outcome::Outcome;
use chronoloop::repro::Repro;

fn main() -> Result<(), Box<dyn Error>> {
    let path = env::args()
        .nth(1)
        .ok_or("usage: failing_step <repro file>")?;
    let repro: Repro = fs::read_to_string(path)?.parse()?;

    // ANCHOR: step
    let (trace, store, outcome) = repro.system().record(repro.seed(), repro.faults())?;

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
