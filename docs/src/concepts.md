# Concepts

This page defines the terms the rest of the guide uses. Names in `code` are types in the library.

## Virtual time

A simulation has its own clock, which starts at zero and counts nanoseconds. An instant on it is a `VirtualTime`, written as seconds with nine decimal places: `15.000000001s`.

The clock never waits. When no task can do anything more, it jumps straight to the next thing scheduled to happen. A simulated day takes as long to run as the work done in it.

This program starts two tasks. Each sleeps for a delay of up to a day, drawn from the seed:

```rust
{{#include ../../examples/virtual_time.rs:run}}
```

It finishes at once, and seed 7 gives the same answer both times:

```console
$ cargo run -q --example virtual_time
seed 7
  first task woke at 31776.043183683s
  second task woke at 85330.142250936s
seed 7
  first task woke at 31776.043183683s
  second task woke at 85330.142250936s
seed 8
  second task woke at 13136.034459446s
  first task woke at 34396.242743285s
```

Virtual time ends at `18446744073.709551615s`, about 584 years. A wait that would go past the end stops there.

## Tasks and the executor

A **task** is a piece of asynchronous Rust code. The `Executor` runs every task on one thread, one at a time. Three rules fix the order:

- Of the tasks that are ready, the one spawned first runs first.
- Of the events due at the same instant, the one scheduled first fires first.
- When a task waits for some work with a time limit, and both finish at the same instant, the work wins.

A running task can start another with `Handle::spawn`, and wait for its result by awaiting the `JoinHandle` it gets back. Dropping that handle does not stop the task. Tasks are numbered in the order they were started.

A wait that is dropped takes its timer with it. An abandoned timeout cannot wake a task, and it cannot move the clock.

If tasks are still waiting and nothing is scheduled, the run cannot go on. `Executor::run` then returns `ExecutorError::Stalled` and names the tasks that are stuck.

## Seeds

A **seed** is a 64-bit number. A `SeededRng` built from it produces the same sequence of random values every time.

A run does not share one generator between all its parts. It draws a fresh seed for the network and for each part that needs one, always in the same order. So a node's delays do not change because another node drew more often.

## The network

A `VirtualNetwork` carries messages between **nodes**. Nodes are numbered from zero in the order they are added, and written `node 0`, `node 1` and so on.

What happens to a message depends on the `Link` it is sent over. Each direction between two nodes is a link of its own, with three settings:

- **Latency**: the shortest and longest time a message can take. The default is 1 to 50 milliseconds.
- **Loss**: the odds that a message disappears. The default is never.
- **Duplication**: the odds that a message arrives twice. The default is never.

Every copy of a message draws its own delay. A message sent later can therefore arrive first.

Sending never fails and never waits. The sender is not told whether the message will arrive.

## Fault schedules

A **fault schedule** is an ordered list of faults to inject into a run. There are two kinds:

- A **partition** stops everything sent over a link.
- A **loss** drops messages on a link at the given odds, in place of the link's own odds.

Each fault names one direction of one link, and a **window** of time. A window includes the instant it starts and excludes the instant it ends. The only exception is a window that lasts `forever`, which includes the end of time.

```text
chronoloop faults
partition on node 0 -> node 1 from 5.000000000s until 20.000000000s
loss 1 in 2 on node 1 -> node 0 from 0.000000000s until forever
```

Three rules are worth remembering:

- **Faults act when a message is sent.** A message already on its way still arrives, even if a partition starts behind it.
- **The first match wins.** If two faults cover the same link at the same instant, the earlier one in the list applies.
- **A schedule adds no events of its own.** The network looks at it when something is sent. A run never stops at an instant only because a fault began or ended there.

A schedule is plain data. It can be saved, compared and cut down, which is what makes shrinking possible.

## Recordings, worlds and traces

A run can leave two kinds of record.

A **recording** is a list of what happened: an instant and a message for each entry. `pingpong` writes one.

A **trace** is a list of **steps**. Each step has an instant, a message, and the name of the state the run was in afterwards. The other systems produce traces. Steps are numbered from zero.

That state is a `World`: a set of named **resources**, each with named **fields**. A field holds a flag, a count, some text or an instant. A field is written as a path, such as `coordinator.round`.

The name of a state is its **state hash**: 64 hexadecimal digits computed from its contents. Two states with the same contents have the same hash. A trace holds only the hashes. The states themselves are kept in a `StateStore`, which keeps each distinct part once. If a step changes one field, the store gains that field, the resource around it and the world around that. Everything else is shared.

A trace therefore needs its states beside it to be useful. The command line gets them by running the simulation again. See [Time travel](time-travel.md).

## Outcomes

An `Outcome` says how a run went. It is either a pass, or a failure with a **reason** and the step it happened at:

```text
failed at step 14: round 3 lost quorum
```

Two failures count as the same failure when their reasons are equal. The step is not compared. Removing a fault can move a failure to another step without making it a different failure.

## Invariants

An **invariant** is something that must stay true of a run. It is a function that reads a `World` and answers yes or no, so it can judge any system that leaves a trace. There are two kinds:

- A **safety** invariant must hold after every step. It is broken at the first step where it does not.
- A **liveness** invariant may stop holding for a while, but must hold again within a given span of virtual time.

A liveness invariant is broken in one of two ways:

- **A step comes after the deadline.** The breach is reported at the step before it, because that step's state was the one standing when time ran out. A step exactly on the deadline is in time.
- **The run ends first.** However little of the span was used, the run stopped without recovering. The breach is reported at the last step.

`invariant::check` returns the first breach of every invariant that was broken, in order of step. A breach becomes an `Outcome`, so sweeping and shrinking work with it directly.
