# Comparison with other tools

Deterministic simulation testing is not new, and chronoloop borrows from the projects on this page. [FoundationDB's simulator](https://apple.github.io/foundationdb/testing.html) and [Antithesis](https://antithesis.com/docs/introduction/welcome/) work in the same area and are not compared here.

The tables describe what each project's own documentation says. They were checked in December 2026 against madsim 0.2.34, turmoil 0.7.2, shuttle 0.9.12 and loom 0.7.3. A project may do more than is listed here.

## What each one tests

| Tool | Tests | Explores by |
|---|---|---|
| chronoloop | Control loops talking over a network | Running many seeds under a fault schedule |
| [madsim](https://docs.rs/madsim/latest/madsim/) | Distributed systems written for an async runtime | Running [many seeds](https://docs.rs/madsim/latest/madsim/attr.test.html) |
| [turmoil](https://docs.rs/turmoil/latest/turmoil/) | Distributed systems, as hosts inside one thread | Network faults, set by hand or by a seeded generator |
| [shuttle](https://docs.rs/shuttle/latest/shuttle/) | Threads and async tasks inside one program | Random scheduling, with other schedulers available |
| [loom](https://docs.rs/loom/latest/loom/) | Threads inside one program | Every valid execution under the C11 memory model, with some documented exceptions |

The first three simulate a network between nodes. Shuttle and loom answer a different question: whether threads that share memory are correct in every order they might run.

## What your code has to change

| Tool | What changes |
|---|---|
| chronoloop | Written against chronoloop's `Clock`, `Rng` and `Network` traits |
| madsim | Dependencies such as `tokio` and `tonic` are [replaced by simulated versions](https://github.com/madsim-rs/madsim#usage), and tests are built with `--cfg madsim` |
| turmoil | Networking uses types that [mirror `tokio::net`](https://docs.rs/turmoil/latest/turmoil/#networking) |
| shuttle | Primitives from `std` are [replaced by shuttle's](https://docs.rs/shuttle/latest/shuttle/#writing-shuttle-tests) |
| loom | Primitives from `std` are [replaced by loom's](https://docs.rs/loom/latest/loom/#writing-tests) |

madsim and turmoil are made to take code already written for `tokio`. chronoloop is not.

## Faults

| Tool | Documented faults |
|---|---|
| chronoloop | Partitions and message loss, each in one direction and for a window of time. Links can also delay and duplicate messages |
| madsim | [Packet loss and latency](https://docs.rs/madsim/latest/madsim/net/struct.Config.html), [cutting a node or one direction of a link](https://docs.rs/madsim/latest/madsim/net/struct.NetSim.html), and [killing, restarting and pausing nodes](https://docs.rs/madsim/latest/madsim/runtime/struct.Handle.html) |
| turmoil | [Latency and message failure rates](https://docs.rs/turmoil/latest/turmoil/struct.Builder.html), and [partitions in one or both directions, held messages, crashes and restarts](https://docs.rs/turmoil/latest/turmoil/struct.Sim.html) |
| shuttle, loom | Not applicable: they vary the order of threads |

madsim and turmoil can crash and restart a node. chronoloop cannot. Both also simulate a file system, which turmoil marks as unstable. chronoloop does not.

## Repeating a failure

| Tool | How a failure is repeated |
|---|---|
| chronoloop | The seed and the fault schedule, saved together in a repro file |
| madsim | The seed, set with [`MADSIM_TEST_SEED`](https://docs.rs/madsim/latest/madsim/attr.test.html) |
| turmoil | The seed, set with [`Builder::rng_seed`](https://docs.rs/turmoil/latest/turmoil/struct.Builder.html#method.rng_seed). Without it, the seed is random |
| shuttle | The failing schedule is printed as a string, and [`shuttle::replay`](https://docs.rs/shuttle/latest/shuttle/#testing-non-deterministic-code) runs it again |
| loom | [Checkpoint files](https://docs.rs/loom/latest/loom/#debugging-loom-failures) that lead back to the failing execution |

## What chronoloop concentrates on

chronoloop is built around control loops, and around what happens after a run has failed:

- **Shrinking.** It cuts the fault schedule down until no single fault can be removed.
- **Recorded states.** Every step of a run names the state it left, so any step can be shown and any two compared.
- **Forking.** A recorded run can be repeated up to a step and continued with another seed.

## Which to choose

- To check code that shares memory between threads, use loom or shuttle. Loom is exhaustive and suits small tests. Shuttle is random and suits larger ones.
- To test an existing distributed system built on `tokio`, look at madsim or turmoil first.
- To model a control loop, and to take its failures apart afterwards, try chronoloop.
