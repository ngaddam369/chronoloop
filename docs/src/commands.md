# Command reference

```console
$ chronoloop --help
Deterministic simulation of infrastructure control loops

Usage: chronoloop <COMMAND>

Commands:
  run        Run a simulation and write the history it produced
  replay     Run again the seed a recorded history names, and check the result still matches it
  trace      Run a simulation and write what it passed through, state by state
  inspect    Show one step of a recorded trace, and the world the run was in after it
  diff       Say what changed between the states two of a recorded trace's steps left the run in
  fork       Run a recorded trace again, drawing from another seed after the instant of one of its steps
  sweep      Run the coordinator over many seeds under a schedule of faults, and say which of them broke
  check      Run the coordinator under a schedule of faults, and say how it went
  shrink     Cut a failing run of the coordinator's faults down to the ones that caused it, and write the repro
  reproduce  Run again what a repro names, and check the failure it expects still comes back
  explain    Run again what a repro names, and show the step it fails at and what that step changed
  hunt       Run the reconciler over many seeds, each under faults drawn from it, and say which broke
  corner     Cut the faults drawn for one of the reconciler's seeds down to the ones that broke it, and write the repro
  help       Print this message or the help of the given subcommand(s)

Options:
  -h, --help     Print help
  -V, --version  Print version
```

## Rules for every command

**Exit codes**

| Code | Meaning |
|---|---|
| 0 | The answer is good news, or the output was written |
| 1 | The answer is bad news, or the command could not be carried out |
| 2 | The command line itself was wrong |

**Where output goes.** Results and good news go to standard output. Bad news goes to standard error, starting with `chronoloop:`. If whatever reads standard output has closed it, as `head` does, that is not treated as a failure.

**Numbers** are written in digits only. A sign is refused:

```console
$ chronoloop run --seed +7
error: invalid value '+7' for '--seed <SEED>': a number is written in digits alone, with no sign

For more information, try '--help'.
$ echo $?
2
```

**Files.** Commands that write a file write it to standard output. Use `>` to save it. A file's name and ending do not matter.

**Systems.** Each command runs one system, except `reproduce` and `explain`, which run the one their file names.

## Recordings: the `pingpong` system

### `run`

`chronoloop run --seed <SEED>`

Runs one exchange of messages and writes a [recording](file-formats.md#recording).

```console
$ chronoloop run --seed 7
chronoloop history seed 7
1.975247157s ping sent
2.007318657s ping received
2.498013357s pong sent
2.536081962s pong received
```

`run` takes no faults. Its two nodes never retry, so a lost message would leave both waiting forever.

### `replay`

`chronoloop replay <PATH>`

Reads a recording, runs its seed again, and checks that the result is the same.

```console
$ chronoloop run --seed 7 > run.history
$ chronoloop replay run.history
seed 7: 4 entries replayed identically
```

A difference is reported at the first line that does not match:

```console
$ sed 's/ping sent/ping lost/' run.history > edited.history
$ chronoloop replay edited.history
chronoloop: the replay diverged at line 2
  recorded: 1.975247157s ping lost
  replayed: 1.975247157s ping sent
```

## Traces: the `ring` system

[Time travel](time-travel.md) shows these commands at work.

### `trace`

`chronoloop trace --seed <SEED>`

Runs the ring and writes a [trace](file-formats.md#trace) of its 20 steps.

```console
$ chronoloop trace --seed 20260919 > run.trace
$ head -2 run.trace
chronoloop trace seed 20260919
step 0 0.941245535s 66edefcab06b5b6ee33404a5dec6d190db5b571b3125fb320af15068d797c3c1 us-east heard from node 1 in round 1
```

### `inspect`

`chronoloop inspect <PATH> --step <STEP>`

Shows one step and the state after it. Steps count from zero.

```console
$ chronoloop inspect run.trace --step 0
step 0 0.941245535s 66edefcab06b5b6ee33404a5dec6d190db5b571b3125fb320af15068d797c3c1 us-east heard from node 1 in round 1
us-east.heard 0.941245535s
us-east.peer "node 1"
us-east.round 1
us-east.waiting false
$ chronoloop inspect run.trace --step 20
chronoloop: the run never reached step 20; it took 20 steps
```

### `diff`

`chronoloop diff <PATH> <BEFORE> <AFTER>`

Shows what changed between the states after two steps.

```console
$ chronoloop diff run.trace 6 7
step 6 -> step 7
~ eu-east.heard 1.138135063s -> 2.879111427s
~ eu-east.round 1 -> 2
```

### `fork`

`chronoloop fork <PATH> --at <STEP> --seed <SEED>`

Runs the trace again and draws from the new seed after the instant of the step. The step named by `--at` is the last one that is certain to be unchanged. Writes a trace.

```console
$ chronoloop fork run.trace --at 8 --seed 99 > forked.trace
$ head -2 forked.trace
chronoloop trace seed 20260919
forked at 3.889674378s to seed 99
```

A trace that is already forked cannot be forked again.

`inspect`, `diff` and `fork` first run the simulation again and compare it with the file. If the file does not match, they show the first difference and stop.

## Failures: the `quorum` system

The [tutorial](tutorial.md) shows these commands at work. The examples here use this file, `trouble.faults`:

```sh
cat > trouble.faults <<'EOF'
chronoloop faults
partition on node 4 -> node 5 from 0.000000000s until forever
partition on node 0 -> node 2 from 14.000000000s until 18.000000000s
loss 1 in 2 on node 0 -> node 3 from 14.000000000s until 18.000000000s
partition on node 4 -> node 0 from 14.000000000s until 18.000000000s
EOF
```

In `quorum`, the coordinator is node 0 and the replicas are nodes 1 to 5.

### `sweep`

`chronoloop sweep --seeds <COUNT> --faults <PATH> [--jobs <COUNT>]`

Runs every seed from 0 up to the count, not including it, under the same faults. Lists the seeds that broke, in order.

```console
$ chronoloop sweep --seeds 8 --faults trouble.faults
chronoloop: 4 of 8 seeds broke
  seed 1: failed at step 14: round 3 lost quorum
  seed 2: failed at step 14: round 3 lost quorum
  seed 5: failed at step 14: round 3 lost quorum
  seed 6: failed at step 14: round 3 lost quorum
```

`--jobs` sets how many seeds run at once, and is 1 unless you say otherwise. It never changes the result. Every seed is run, even after one has broken.

### `check`

`chronoloop check --seed <SEED> --faults <PATH>`

Runs one seed and says whether it held up.

```console
$ chronoloop check --seed 1 --faults trouble.faults
chronoloop: seed 1: failed at step 14: round 3 lost quorum
$ chronoloop check --seed 0 --faults trouble.faults
seed 0: held up under 4 faults
```

The number of faults is the number in the file:

```console
$ head -2 trouble.faults > one.faults
$ chronoloop check --seed 1 --faults one.faults
seed 1: held up under 1 fault
```

### `shrink`

`chronoloop shrink --seed <SEED> --faults <PATH>`

Cuts the faults down to the ones the failure needs, and writes a [repro](file-formats.md#repro).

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

The seed has to break under the faults. If it holds up, there is nothing to shrink:

```console
$ chronoloop shrink --seed 0 --faults trouble.faults
chronoloop: seed 0 held up under the faults it was given, so there is nothing to reduce
```

### `reproduce`

`chronoloop reproduce <PATH>`

Runs what a repro names and checks that the same failure comes back. It reads repros of both `quorum` and `reconciler`.

```console
$ chronoloop reproduce bug.repro
seed 1: failed at step 14: round 3 lost quorum, as the repro expects
```

Only the reason has to match. The step may differ. If the failure does not come back, `reproduce` shows both sides and exits with code 1:

```console
$ sed 's/round 3/round 4/' bug.repro > other.repro
$ chronoloop reproduce other.repro
chronoloop: seed 1 does not reproduce what the repro names
  expected: failed at step 14: round 4 lost quorum
  produced: failed at step 14: round 3 lost quorum
```

A repro of a system that chronoloop does not come with is refused:

```console
$ sed 's/quorum seed/my-system seed/' bug.repro > theirs.repro
$ chronoloop reproduce theirs.repro
chronoloop: line 1: no system known here is called "my-system"
```

### `explain`

`chronoloop explain <PATH>`

Runs what a repro names and shows the step it fails at: the state after it, and what changed from the step before. It reads the same files as `reproduce`.

```console
$ chronoloop explain bug.repro
seed 1: failed at step 14: round 3 lost quorum

step 14 17.000000000s c365e5a817dc1cf0ae000e169ab1017c4f2ff3a4575fbcc95add2707fe319a99 round 3 closed with 2 of 5 acknowledgements
coordinator.acks 2
coordinator.quorum false
coordinator.round 3
replica-0.at 15.169994007s
replica-0.round 3
replica-1.at 10.265036746s
replica-1.round 2
replica-2.at 10.272208342s
replica-2.round 2
replica-3.at 10.158862598s
replica-3.round 2
replica-4.at 15.176192989s
replica-4.round 3

step 13 -> step 14
~ coordinator.acks 5 -> 2
~ coordinator.quorum true -> false
~ coordinator.round 2 -> 3
```

The step shown is the one this run failed at, which may not be the one the file names. If the run fails at its first step, there is no earlier step, and the last part is left out. If the failure does not come back, `explain` says so in the same words as `reproduce`, and exits with code 1.

## Drawn faults: the `reconciler` system

These two commands take no fault file. They draw six faults for each seed from the seed itself, so nobody has to guess where a bug might be.

The 500 seeds that the project's tests run all hold up, so for those `hunt` reports good news and `corner` has nothing to cut down. They found a real bug in an earlier version. [Design and limitations](design.md#a-bug-it-found) tells that story.

### `hunt`

`chronoloop hunt --seeds <COUNT> [--jobs <COUNT>]`

Runs every seed below the count, each under its own drawn faults. Works like `sweep` otherwise.

```console
$ chronoloop hunt --seeds 500 --jobs 8
hunted 500 seeds under faults drawn from each: every one held up
```

### `corner`

`chronoloop corner --seed <SEED>`

Cuts one seed's drawn faults down to the ones that broke it, and writes a repro. Works like `shrink` otherwise.

```console
$ chronoloop corner --seed 5
chronoloop: seed 5 held up under the faults it was given, so there is nothing to reduce
```
