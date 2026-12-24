# Tutorial: from a failing seed to a repro

This page takes one failure from "some seeds break" to a six-line file that reproduces it. Four commands do the work: `sweep`, `check`, `shrink` and `reproduce`. A fifth, `explain`, shows what the run looked like when it failed.

It uses `quorum`, one of the systems that come with chronoloop.

## The system

A **coordinator** talks to five **replicas**. The coordinator is node 0. The replicas are nodes 1 to 5, and the run calls them `replica-0` to `replica-4`.

There are five rounds. Round *n* opens at 5 × *n* seconds, so round 3 opens at 15 seconds. In each round:

1. The coordinator sends the round's number to every replica.
2. Each replica thinks for up to 200 milliseconds, then acknowledges it.
3. The coordinator counts acknowledgements until it has all five or 2 seconds have passed.

A round needs a **quorum**: three acknowledgements out of five. A round that closes with fewer is a failure.

The network here loses nothing by itself. Only injected faults can break a run.

## Write a fault schedule

Save these six faults as `trouble.faults`:

```sh
cat > trouble.faults <<'EOF'
chronoloop faults
partition on node 4 -> node 5 from 0.000000000s until forever
partition on node 0 -> node 1 from 0.000000000s until 1.000000000s
loss 1 in 4 on node 5 -> node 0 from 20.000000000s until 25.000000000s
partition on node 0 -> node 2 from 14.000000000s until 18.000000000s
loss 1 in 2 on node 0 -> node 3 from 14.000000000s until 18.000000000s
partition on node 4 -> node 0 from 14.000000000s until 18.000000000s
EOF
```

A **partition** stops every message on a link while it lasts. A **loss** drops them at the odds given.

## Sweep: find a seed that breaks

`sweep` runs the system once for each seed, all under the same faults. `--seeds 20` means seeds 0 to 19. `--jobs 4` runs four at a time, which changes only how long it takes.

```console
$ chronoloop sweep --seeds 20 --jobs 4 --faults trouble.faults
chronoloop: 6 of 20 seeds broke
  seed 1: failed at step 14: round 3 lost quorum
  seed 2: failed at step 14: round 3 lost quorum
  seed 5: failed at step 14: round 3 lost quorum
  seed 6: failed at step 14: round 3 lost quorum
  seed 15: failed at step 14: round 3 lost quorum
  seed 17: failed at step 14: round 3 lost quorum
$ echo $?
1
```

Six seeds broke and fourteen held up. The faults are the same for all of them. What differs is chance: how long each message took, and whether the 1 in 2 loss dropped the message to node 3.

Failures go to standard error with exit code 1. A clean sweep goes to standard output with exit code 0.

## Check: look at one seed

`check` runs a single seed and says how it went:

```console
$ chronoloop check --seed 1 --faults trouble.faults
chronoloop: seed 1: failed at step 14: round 3 lost quorum
$ chronoloop check --seed 0 --faults trouble.faults
seed 0: held up under 6 faults
```

`failed at step 14` counts the steps of the run's trace, starting from zero.

## Shrink: find the faults that matter

Six faults went in, but which of them caused the failure? `shrink` removes faults, shortens windows and lowers odds. It runs the system again after every change, and keeps a change only if the run still fails for the same reason.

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

The result is a **repro**: the system, the seed, the failure to expect, and the faults that are left.

Three faults are gone because they never touched the failure:

- Node 4 and node 5 are both replicas, and replicas do not talk to each other.
- Nothing is sent to node 1 in the first second. Round 1 opens at 5 seconds.
- Losing node 5's reply in round 4 costs that round one acknowledgement. It can spare two.

The three that remain each cost round 3 one acknowledgement, which leaves two:

- The question to node 2 is stopped by the partition.
- The question to node 3 is dropped.
- Node 4 gets the question, but its reply is stopped.

The windows now show exactly when. The coordinator sends its questions at 15 seconds, so a cut one nanosecond long at that instant is enough. Node 4 replies when it has finished thinking, which under seed 1 is at `15.167253614s`.

### What shrinking promises

- The schedule it returns was run, and failed for the same reason.
- No single fault in it can be removed without losing the failure.

It does **not** promise the smallest possible schedule. Windows and odds are narrowed by bisection, trying the middle value and keeping the half that still fails. A shorter outage lets different messages through, which changes everything after it, so bisection can stop at a small value that is not the smallest.

The seed is never changed. The failure belongs to that seed.

## Reproduce: check that the failure comes back

```console
$ chronoloop reproduce bug.repro
seed 1: failed at step 14: round 3 lost quorum, as the repro expects
$ echo $?
0
```

`reproduce` reads everything it needs from the file. Here a failure is good news, because it is what the file promised.

The match is made on the reason, "round 3 lost quorum". The step may differ.

The seed is part of the repro. Everything from the third line on is a fault schedule, so it can be cut out and tried with another seed:

```console
$ tail -n +3 bug.repro > smaller.faults
$ chronoloop check --seed 0 --faults smaller.faults
seed 0: held up under 3 faults
```

## Look at the failing step

The next question is what the run looked like at step 14. `explain` runs the repro again and shows the step it fails at:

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

It has three parts:

- **The verdict**, as `check` gives it.
- **The failing step**, and the state of the whole system after it. The long number is the hash of that state.
- **What the step changed**, compared with the step before.

`replica-1`, `replica-2` and `replica-3` still show round 2, so they are the ones that went missing. They are nodes 2, 3 and 4, the nodes named in the repro.

## After a fix

When the bug is fixed, the same file shows that too. `reproduce` then reports that the failure did not come back, and exits with code 1. [Design and limitations](design.md#a-bug-it-found) tells the story of a repro that went that way.
