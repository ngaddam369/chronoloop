# Using your own system

You can run a control loop of your own under chronoloop, judge it, sweep it and shrink its failures. This page builds one from start to finish.

## What to know first

- **Your code must use chronoloop's traits.** Existing `tokio` code does not run unmodified. Your loop asks for the time, for random values and for messages through the `Clock`, `Rng` and `Network` traits.
- **The command line does not know your system.** Its commands run only the built-in systems. You call the library from a test or a program of your own.
- **chronoloop only simulates.** It has no clock or network for production. The same loop can run there if you implement the traits for it. [Running the same loop for real](#running-the-same-loop-for-real) shows how.
- **The crate is version 0.1.0 and is not on crates.io.** Depend on it by its git address:

```toml
# Needs Rust 1.101.0 or later.
[dev-dependencies]
chronoloop = { git = "https://github.com/ngaddam369/chronoloop" }
```

The complete program is [`examples/own_system.rs`](https://github.com/ngaddam369/chronoloop/blob/master/examples/own_system.rs).

## The system

A controller keeps three replicas of a web server running. It asks an API server how many there are, and asks for the missing ones to be started. These are the messages:

```rust
{{#include ../../examples/own_system.rs:messages}}
```

## 1. Write the loop against the traits

The controller wakes every five seconds. `Clock` gives it time and `Network` gives it messages. It has no way to reach the real clock or a socket.

```rust
{{#include ../../examples/own_system.rs:controller}}
```

This code has a bug. The `Trusting` version sends its requests once, sets `asked`, and never looks again. If a request is lost, nobody notices. The `Looking` version ignores `asked` and checks on every pass.

Two habits matter in simulated code:

- **Give every wait a limit.** `clock.timeout` stops waiting after a while. A task that waits forever for a lost message stalls the run, and `Executor::run` returns an error.
- **Take time and randomness only from the traits.** A `HashMap`'s order, the system clock or a second thread would make two runs of one seed differ. chronoloop cannot stop you from using them.

## 2. Write down what happens

The server is the part that knows the truth, so it keeps the record. It notes every change as it makes it:

```rust
{{#include ../../examples/own_system.rs:observe}}
```

## 3. Describe the state

A trace needs the state after each step as a `World`: named resources, each with named fields.

```rust
{{#include ../../examples/own_system.rs:world}}
```

Making a `Name` can fail, because a name cannot be empty, contain a line break or contain a dot. A task has nobody to report an error to, so this is done after the run.

## 4. Run it

```rust
{{#include ../../examples/own_system.rs:run}}
```

The parts are:

- `Executor` runs the tasks. Its handle is the `Clock`.
- `VirtualNetwork` carries the messages. The number of a node, and so its name in a fault schedule, is the order it was added in.
- Each generator gets a seed drawn from the run's seed. Always draw them in the same order, because a different order gives a different run. The controller and server here make no random choices. If yours do, pass each of them a `SeededRng` of its own, the way the network gets one.
- `StateStore` keeps the states, and `Trace` puts the steps in order.

## 5. Say what must stay true

An `Invariant` is a function that reads a `World`. This one is a liveness invariant: replicas may be missing for a while, but not for more than eight seconds, and not when the run ends.

```rust
{{#include ../../examples/own_system.rs:judge}}
```

An invariant takes a plain function, so it cannot capture variables. Anything it needs has to be in the `World`.

Its reason should say *what* broke, without details that vary between runs. Two failures count as the same when their reasons are equal, and shrinking depends on that.

## 6. Sweep and shrink

`sweep` and `shrink` both take a function that runs the system, so they work with any system:

```rust
{{#include ../../examples/own_system.rs:main}}
```

There are two faults. The first drops half of what the controller sends in the first second. The second cuts the server's replies from 10 to 15 seconds.

```console
$ cargo run -q --example own_system
Trusting: 8 of 20 seeds broke
seed 4: failed at step 2: replicas stayed missing

chronoloop repro web-trusting seed 4
failed at step 2: replicas stayed missing
chronoloop faults
loss 1 in 2 on node 0 -> node 1 from 0.474044135s until 0.474044136s

step 2: 0.706315435s replica 2 started
web.running 2
web.wanted 3

Looking: 0 of 20 seeds broke
```

The sweep finds the bug in 8 of 20 seeds. Shrinking the first one removes the second fault and narrows the first to one nanosecond, the instant the controller sends its three requests. Two arrive and one is lost. The world shows the result: three wanted, two running, and nothing that will change it.

The `Looking` version holds up under the same faults. It loses the same message, looks again five seconds later, and asks again.

## Compare two steps

`diff::list` shows the state behind a step, and `diff::diff` shows what changed between two. Both work with any trace and its store. Here they show the step a repro fails at, which is what `chronoloop explain` does for the built-in systems:

```rust
{{#include ../../examples/failing_step.rs:step}}
```

`System::record` runs a built-in system. For your own, use your function that returns the trace and the store. The complete program is [`examples/failing_step.rs`](https://github.com/ngaddam369/chronoloop/blob/master/examples/failing_step.rs).

## Save a failure

A `Repro` is a failure as text: the system, the seed, the failure to expect, and the faults. The program above prints one for the seed it shrank. Put that text in a file, and a test can run it again later.

The file names the system it is of. `Repro<S>` takes the name from a type of yours that implements `Display` and `FromStr`. Here that is `Version`:

```rust
{{#include ../../examples/own_system.rs:name}}
```

Reading the file back gives everything needed to run it again:

```rust
{{#include ../../examples/own_system.rs:reproduce}}
```

A repro of any other system is refused when it is read. Without that, it would run against the wrong code, and the bug would look fixed. If you want to accept any name, use `Repro<Name>` and compare it yourself.

`chronoloop reproduce` knows only the built-in systems, so it refuses your files. Your own program has to run them.

`Trace`, `Recording`, `FaultSchedule` and `Outcome` can be written and read back in the same way. [File formats](file-formats.md) describes each one.

## Fork your system

A fork runs the system again and changes the seed partway through. To support it, build the network and each task with a `ForkedRng` in place of a `SeededRng`. `systems::ring` is a complete example: `ring::run` and `ring::forked` share all of their code except for that choice.

## Running the same loop for real

The loop asks for a `Clock` and a `Network` and does not know which ones it has. So it can also run in production, over a clock and a network that you write. Such a run is not repeatable, because nothing in it comes from a seed.

There are two ways to do it.

### Implement `Network`

This fits a loop whose real transport carries messages. Here is a loop and its server, written against the traits:

```rust
{{#include ../../examples/real_network.rs:loop}}
```

This is `Network` over UDP sockets:

```rust
{{#include ../../examples/real_network.rs:real}}
```

`Delivery::new` makes what `recv` hands back, and `NodeId::from_index` makes the addresses. The real clock is shorter, and is in the complete program, [`examples/real_network.rs`](https://github.com/ngaddam369/chronoloop/blob/master/examples/real_network.rs). It runs the same loop both ways:

```console
$ cargo run -q --example real_network
simulated:
node 1 says 3 replicas are running
over UDP:
node 1 says 3 replicas are running
```

To keep it short, the example checks its sockets every millisecond. In production you would use your async runtime's sockets and timers instead.

### Write a trait of your own

This fits a loop that makes calls to a client, as a Kubernetes operator does. Name the calls in a trait:

```rust
{{#include ../../examples/own_trait.rs:trait}}
```

Then implement that trait over the simulated network:

```rust
{{#include ../../examples/own_trait.rs:simulated}}
```

The production half would implement `Api` over your real client. It is not shown, because this repository does not contain one. The complete simulated half is [`examples/own_trait.rs`](https://github.com/ngaddam369/chronoloop/blob/master/examples/own_trait.rs):

```console
$ cargo run -q --example own_trait
3 replicas are running
```
