# chronoloop

A deterministic simulation engine for infrastructure control loops, written in Rust. It runs a loop in simulated time, finds seeds that break it, and cuts each failure down to its cause.

**[Read the guide](https://ngaddam369.github.io/chronoloop/)**

## The problem

A control loop keeps comparing what should exist with what does, and acts to close the gap. Kubernetes operators, reconcilers and provisioning state machines are control loops.

They fail in ways that are hard to reproduce. The bug may need a slow API call, a retry, a teardown and a replica that has not caught up yet, in one particular order. You see it once in production and never again in a test environment.

## The approach

chronoloop runs the loop on one thread, with a simulated clock and a simulated network. Two things decide a run:

- The **seed**, a number that every random choice is drawn from.
- The **fault schedule**, a list of outages and losses to inject.

The same two give the same run, byte for byte. So a failure can be:

- **Shrunk**: its fault schedule is reduced until no single fault can be removed.
- **Saved** as a repro, a text file of a few hundred bytes that brings the failure back.
- **Explored**: look at any step of a run, compare two steps, or fork the run at a step to see what another seed would have done.

## Install

The crate is not on crates.io. It needs Rust 1.101.0 or later:

```sh
cargo +1.101.0 install --locked --git https://github.com/ngaddam369/chronoloop
```

## Quickstart

`quorum` is one of the systems that come with chronoloop. A coordinator (node 0) asks five replicas (nodes 1 to 5) for acknowledgements, over five rounds, and each round needs three. Give it some faults:

```sh
cat > trouble.faults <<'EOF'
chronoloop faults
partition on node 4 -> node 5 from 0.000000000s until forever
partition on node 0 -> node 2 from 14.000000000s until 18.000000000s
loss 1 in 2 on node 0 -> node 3 from 14.000000000s until 18.000000000s
partition on node 4 -> node 0 from 14.000000000s until 18.000000000s
EOF
```

Run eight seeds to see which ones break:

```console
$ chronoloop sweep --seeds 8 --faults trouble.faults
chronoloop: 4 of 8 seeds broke
  seed 1: failed at step 14: round 3 lost quorum
  seed 2: failed at step 14: round 3 lost quorum
  seed 5: failed at step 14: round 3 lost quorum
  seed 6: failed at step 14: round 3 lost quorum
```

Shrink the first failure to the faults that caused it. One fault goes, and the others narrow to a single nanosecond:

```console
$ chronoloop shrink --seed 1 --faults trouble.faults > bug.repro
$ cat bug.repro
chronoloop repro quorum seed 1
failed at step 14: round 3 lost quorum
chronoloop faults
partition on node 0 -> node 2 from 15.000000000s until 15.000000001s
loss 1 in 2 on node 0 -> node 3 from 15.000000000s until 15.000000001s
partition on node 4 -> node 0 from 15.167253614s until 15.167253615s
```

The file is enough to bring the failure back:

```console
$ chronoloop reproduce bug.repro
seed 1: failed at step 14: round 3 lost quorum, as the repro expects
```

`chronoloop explain bug.repro` shows the step it fails at, the state at that point, and what changed. The [tutorial](https://ngaddam369.github.io/chronoloop/tutorial.html) goes through all of it.

## Commands

| Command | What it does | System |
|---|---|---|
| `run` | Runs a simulation and writes a recording of what happened | `pingpong` |
| `replay` | Runs a recording's seed again and checks that it still matches | `pingpong` |
| `trace` | Runs a simulation and writes a trace, with the state after every step | `ring` |
| `inspect` | Shows one step of a trace and the state behind it | `ring` |
| `diff` | Shows what changed between two steps of a trace | `ring` |
| `fork` | Runs a trace again, drawing from another seed after a given step | `ring` |
| `sweep` | Runs many seeds under a fault schedule and lists the ones that broke | `quorum` |
| `check` | Runs one seed under a fault schedule and says how it went | `quorum` |
| `shrink` | Cuts a failing schedule down to the faults that matter and writes a repro | `quorum` |
| `reproduce` | Runs a repro and checks that its failure comes back | `quorum`, `reconciler` |
| `explain` | Shows the step a repro fails at, and what that step changed | `quorum`, `reconciler` |
| `hunt` | Runs many seeds, each under faults drawn from the seed itself | `reconciler` |
| `corner` | Cuts one seed's drawn faults down and writes a repro | `reconciler` |

The [command reference](https://ngaddam369.github.io/chronoloop/commands.html) has the details of each.

## Your own control loop

The commands run only the systems above. To simulate a loop of your own, use chronoloop as a library and write the loop against its traits. The guide [builds one from start to finish](https://ngaddam369.github.io/chronoloop/library.html).

## A bug it found

`reconciler` is a control loop that keeps databases replicated across regions. An earlier version could destroy a database's data: it deleted an old primary copy before the new one had caught up. No one pointed chronoloop at that. Under faults drawn at random, 50 of 500 seeds lost data, and shrinking reduced the first to a single fault.

The bug is fixed, and the same 500 seeds now hold up. [The guide tells the story](https://ngaddam369.github.io/chronoloop/design.html#a-bug-it-found), and the repro is kept in `tests/fixtures/lost-data.repro` as a record.

## Limits

- It samples seeds. A clean sweep does not prove that no bug exists.
- Existing `tokio` code does not run unmodified.
- Faults are partitions and message loss. It does not inject crashes or restarts.

[The full list](https://ngaddam369.github.io/chronoloop/design.html#limitations) is in the guide.

## Prior art

Deterministic simulation testing is not new. [madsim](https://github.com/madsim-rs/madsim), [turmoil](https://github.com/tokio-rs/turmoil), [shuttle](https://github.com/awslabs/shuttle), [loom](https://github.com/tokio-rs/loom), FoundationDB's simulator and Antithesis all came before it, and chronoloop borrows from their ideas. The guide has a [comparison](https://ngaddam369.github.io/chronoloop/comparison.html), including when to choose one of them instead.

## Development

`make verify` formats, builds, lints, tests and audits. `make local-validation` runs the slower tests, in debug and in release. `make docs-build` builds the guide.

## License

Apache-2.0. See [LICENSE](LICENSE).
