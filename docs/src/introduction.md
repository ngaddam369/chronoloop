# Introduction

chronoloop runs control loops in simulated time, so that a failure can be repeated, inspected and cut down to its cause.

A **control loop** is a program that keeps comparing what should exist with what does exist, and acts to close the gap. Kubernetes operators, reconcilers and provisioning state machines are all control loops.

## The problem

Control loops fail in ways that are hard to reproduce. The bug may need a slow API call, a retry, a teardown and a replica that has not caught up yet, all in one particular order. You see it once in production and never again in a test environment.

## What chronoloop does

chronoloop runs the loop on one thread against a simulated clock and a simulated network. Two inputs decide everything that happens:

- The **seed** is a number. Every random choice in the run is drawn from it: how long each message takes, whether a message is lost, how long a node thinks.
- The **fault schedule** is a list of outages and losses to inject, each with the time it starts and ends.

The same seed and the same schedule give the same run, byte for byte. That is what makes the rest possible:

- **Sweep** many seeds to find one that breaks.
- **Shrink** the fault schedule until no single fault can be removed without the failure going away.
- **Save** the result as a repro, a small text file that reproduces the failure later.
- **Travel** through a recorded run: look at any step, compare two steps, or fork the run at a step to see what a different seed would have done from there.

chronoloop samples seeds. A clean sweep means none of those seeds broke. It does **not** prove that no seed can.

## Who it is for

There are two ways to use it:

- **From the command line**, with the systems that come with it. This is the quickest way to see what the engine does. Start with the [tutorial](tutorial.md).
- **As a Rust library**, with a control loop of your own. See [Using your own system](library.md), which begins with what is not supported.

## The systems that come with it

A **system** is the code being simulated: some nodes, and the messages between them.

| System | What it is | Takes faults | Commands |
|---|---|---|---|
| `pingpong` | Two nodes exchange one message and one reply | No | `run`, `replay` |
| `ring` | Four nodes pass messages around a ring for five rounds | No | `trace`, `inspect`, `diff`, `fork` |
| `quorum` | A coordinator asks five replicas for acknowledgements, over five rounds | Yes | `sweep`, `check`, `shrink`, `reproduce`, `explain` |
| `reconciler` | A control loop keeps two databases replicated across regions | Yes | `hunt`, `corner`, `reproduce`, `explain` |
| `replog` | Five replicas keep a log, in the style of Raft, for three clients | Yes | None: library only |

## Install

The crate is not on crates.io. Install the command from the repository:

```sh
cargo +1.101.0 install --locked --git https://github.com/ngaddam369/chronoloop
```

The crate needs Rust 1.101.0 or later. `cargo install` uses your default toolchain rather than the one the repository asks for, which is why the command names a version.

To run the examples in this guide as well, clone the repository. Inside it, `rustup` picks the right toolchain by itself:

```sh
git clone https://github.com/ngaddam369/chronoloop
cd chronoloop
cargo build --release
```

The binary is then `target/release/chronoloop`. The guide writes it as `chronoloop`.

## Reading this guide

[Concepts](concepts.md) defines the terms the other pages use. The [tutorial](tutorial.md) and [time travel](time-travel.md) pages can be followed at a terminal. The [command reference](commands.md) and [file formats](file-formats.md) are for looking things up. [Design and limitations](design.md) says why it is built this way and what it cannot do.
