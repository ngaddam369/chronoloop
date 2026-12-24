# Design and limitations

This page explains how chronoloop keeps a run repeatable, why some parts are built the way they are, and what it cannot do.

## The promise

A run is decided by its seed and its fault schedule. The same two always give the same run.

## How the promise is kept

| Rule | What it rules out |
|---|---|
| Time comes only from the virtual clock | Results that depend on how fast the machine is |
| Every random choice comes from the seed | Results that cannot be repeated |
| Simulated state is kept in ordered collections | Iteration order that changes between runs, as a `HashMap`'s does |
| A simulation runs on one thread | The operating system deciding what runs next |
| Ties are broken by a fixed rule | Two events at the same instant swapping places |
| No memory address reaches a state, a hash or a record | Addresses that change every time a program starts |

Several things hold these rules in place:

- **A scan of the source.** `tests/audit.rs` reads every file in `src/` and `tests/` and fails if it finds a forbidden name, such as `Instant::now`, `HashMap` or `thread::spawn`. It works by name, so it catches known mistakes and not new ones.
- **Recorded runs.** Tests compare whole runs with text saved in the repository. `make local-validation` does this in debug and in release builds.
- **A long sweep.** The same command takes a system that loses, repeats and reorders messages, runs it twice under each of 20,000 seeds, and checks that the two runs match.
- **The build.** The random number crates are built without support for operating system entropy.

Seed sweeps do use threads. Each seed is a complete simulation on one thread, and nothing is shared between them. The results are put in seed order afterwards, so the number of threads never changes them. `src/sweep.rs` is the only file the scan allows to start one.

## How the parts fit together

```mermaid
flowchart TD
    seed([seed]) --> rng[SeededRng]
    faults([fault schedule]) --> net[VirtualNetwork]
    rng --> net
    rng --> sys
    subgraph sim[one thread]
        exec[Executor: clock and event queue] --> sys[your system's tasks]
        net <--> sys
    end
    sys --> trace[Trace]
    sys --> store[StateStore]
    trace --> check[invariant check]
    store --> check
    check --> outcome([Outcome])
    outcome --> sweep[sweep: many seeds]
    outcome --> shrink[shrink: fewer faults]
    shrink --> repro([Repro])
    trace --> diff[list, diff and fork]
    store --> diff
```

A system runs as tasks on the `Executor`. It leaves a `Trace` and a `StateStore`. Judging a run and comparing its steps need only those two. Sweeping, shrinking and forking run the system again.

## Design decisions

### Its own executor

chronoloop has no dependency on an async runtime. The order in which tasks run is the basis of the promise, so the rules for it are in this repository, where its tests can hold them.

### Timers that can be taken back

A control loop often sets a timeout and then finishes in time. A leftover timer would fire later, and could move the clock to an instant that means nothing. So the event queue can remove one event by name, and every wait removes its own timer when it is dropped.

### Faults are data

Faults are a list the network reads, not calls made while the system runs. A list can be saved, compared, and made smaller. Shrinking depends on that.

### States are trees of hashes

The hash of a state is computed from the hashes of its parts. A part that did not change keeps its hash, so the store keeps it once, however many steps contain it. A comparison of two states skips every part whose hashes agree. Its cost depends on how much changed, not on how much there is.

### Shrinking in three moves

`shrink` first drops faults, by delta debugging: it tries removing half of the list, then smaller and smaller pieces, down to single faults. Then it shortens each window and lowers each loss's odds, by bisection. It repeats all three until a whole pass changes nothing, because shortening one fault can make another unnecessary.

### The order of random draws

For each message, the network draws in this order: whether it is lost, its delay, whether it is duplicated, and the duplicate's delay. The order is fixed, because changing it would change every run ever recorded.

An injected loss is drawn in place of the link's own, so a loss at the link's own odds changes nothing. A partition stops the message before anything is drawn. Either one can change which messages get through, and with them every draw that follows. That is why `shrink` runs the system again for every change it tries.

### Failures are matched by reason

Removing a fault often moves a failure to a different step. If the step had to match, almost nothing could be shrunk. So the reason alone identifies a failure, and it should name what broke. `quorum` names the round in its reason, so losing round 4 is not mistaken for losing round 3.

### Judged from the outside

`quorum`, `reconciler` and `replog` are all judged by invariants that read only the recorded states, the same ones `diff` compares. A system does not report on itself.

## The larger systems

### reconciler

This is a control loop. A controller wakes every five seconds, asks an API server what is wanted and what exists, and asks for the difference. If it asked for anything, it looks again a second later. The server keeps two databases, each with a primary copy and standby copies in other regions. Nothing is ready at once: a copy has to be created, and a standby then has to catch up with its primary.

The controller is **level-triggered**. It decides from the current state alone, and remembers nothing between passes. A lost request is made again on the next pass, because the state still falls short. A controller that restarts makes the same decisions as one that never stopped.

One action is dangerous. Deleting a primary while no standby has caught up destroys the database's data.

It is judged by two invariants: no database that is still wanted loses its data, and the run does not end short of what was asked.

### replog

This is a replicated log in the style of Raft. Five replicas elect a leader, and three clients send it commands. It shows that the engine is not limited to control loops. It is available only from the library, as `systems::replog::run`.

Before a replica stands for election, it asks the others whether it could win. A replica whose log is behind is refused, both then and in the real vote.

Four invariants judge it:

- No two replicas lead in the same term.
- An entry that was committed never changes.
- The order in which commands were applied is **linearizable**: a command that finished before another was sent is applied before it.
- By the end of the run, every command is committed and every replica has applied it.

It has one known weakness, written in its own documentation. A leader that can send but not receive keeps its followers and commits nothing.

## A bug it found

An earlier version of the `reconciler` controller could lose a database's data. A hunt found it, with nobody pointing at it. This section is history: the bug is fixed, and the repro no longer reproduces.

At 23 seconds the run changes its mind about one database, `users`. Its primary should move from `west` to `east`, where a standby already is. The old controller asked for `west` to be deleted as soon as nothing was wanted there. Usually `east` had caught up by then, and nothing was lost.

`hunt` draws six faults for each seed. It knows which two nodes talk to each other and when the last passes begin, and nothing about databases. Every drawn fault is over by 30 seconds, which leaves the last five of the controller's ten passes clear for it to recover. At commit `712ae86`, the last one with the old controller, 50 of 500 seeds lost data. The lowest was seed 5:

```text
$ chronoloop hunt --seeds 6
chronoloop: 1 of 6 seeds broke
  seed 5: failed at step 16: lost data
```

`corner` cut the six faults down to one:

```text
$ chronoloop corner --seed 5
chronoloop repro reconciler seed 5
failed at step 17: lost data
chronoloop faults
loss 8 in 10 on node 0 -> node 1 from 5.877789004s until 10.000000001s
```

That is a stretch of loss just as the controller makes its first requests. These are the steps for `users` in that run:

```text
15.757545613s create users in east as standby
15.792260542s create users in west as primary
19.376712404s users in west ready
19.465180143s users in east catching up
23.000000000s users wanted with primary east and standbys south
25.759882513s delete users in west
31.442316803s users in east ready
```

The lost requests held everything up by about ten seconds. When the order to move came, `east` was still catching up. The controller deleted `west` anyway, and the only complete copy went with it.

The fix changes one decision. The controller never deletes the primary of a database that is still wanted. It waits until the standby has caught up, promotes it, looks again, and deletes the old copy once that has stepped down.

The repro is kept in the repository as `tests/fixtures/lost-data.repro`. Today it says that the bug is gone:

```console
$ chronoloop reproduce tests/fixtures/lost-data.repro
chronoloop: seed 5 does not reproduce what the repro names
  expected: failed at step 17: lost data
  produced: passed
$ echo $?
1
$ chronoloop hunt --seeds 500 --jobs 8
hunted 500 seeds under faults drawn from each: every one held up
```

To see it fail, build commit `712ae86` and run the same commands there.

## Limitations

| Limitation | Detail |
|---|---|
| It samples | A clean sweep covers the seeds it ran and nothing more. Proving that a design has no such bug is the job of model checkers such as [TLA+](https://lamport.azurewebsites.net/tla/tla.html) and [stateright](https://github.com/stateright/stateright) |
| Code must use its traits | Existing `tokio` code does not run unmodified |
| It has no production clock or network | Running the same loop for real means [implementing the traits](library.md#running-the-same-loop-for-real) yourself |
| The command line runs only built-in systems | Your own system is run from Rust code, and so is a repro of it |
| `inspect`, `diff` and `fork` read only `ring` traces | For the other systems, `explain` shows the step a repro fails at. Any other step needs [the library](library.md#compare-two-steps) |
| Only `ring` can be forked as it stands | Another system has to be written to support it |
| A run can be forked once | A fork of a fork is refused |
| Two kinds of fault | Partitions and losses. There are no injected crashes, restarts, disk faults or clock skew |
| Shrinking finds a small schedule | Not always the smallest. The seed is not shrunk |
| The scan works by name | It cannot see every way of breaking a rule, such as a memory address printed through a pointer |
| Names can hold spaces | A resource called `a -> b` would make a comparison hard to read |
