# Time travel

A recorded run can be read like a book: open it at any step, compare two steps, or go back to a step and see how the story could have gone differently. Four commands do this: `trace`, `inspect`, `diff` and `fork`.

All four use `ring`. Four nodes, named after regions, stand in a ring. Five times each, a node waits a while, sends a message to the next node, and waits to hear from the one behind it. Each time it hears something, it writes down what it now knows. That makes 20 steps.

## Record a trace

A **trace** lists every step of a run: its number, when it happened, the hash of the state afterwards, and a message.

```console
$ chronoloop trace --seed 20260919 > run.trace
$ head -5 run.trace
chronoloop trace seed 20260919
step 0 0.941245535s 66edefcab06b5b6ee33404a5dec6d190db5b571b3125fb320af15068d797c3c1 us-east heard from node 1 in round 1
step 1 1.138135063s 1245a08f6b868c2359b9fb878fc0060cc19d969ddd404617c1e2836e41dd5c3d eu-east heard from node 0 in round 1
step 2 1.149975867s 551ea7d92b7fe2b03804b0a632163f7d98463f33d637bb84ed550ea963a30c2c ap-south heard from node 2 in round 1
step 3 1.163535484s 995e1c5cc13572e31e596945ef48372a631d3ae15c42fbbdb3f8222f8723bfff eu-west heard from node 3 in round 1
```

The **state hash** is a name for everything the run knew at that point. The file holds the names and not the states.

## Inspect a step

`inspect` shows one step and the state behind it:

```console
$ chronoloop inspect run.trace --step 7
step 7 2.879111427s ecc42d317938900b695cf0a85c58da1dc374058d43ed9c8ef62d43d0e759e9dd eu-east heard from node 0 in round 2
ap-south.heard 2.763161469s
ap-south.peer "node 2"
ap-south.round 2
ap-south.waiting false
eu-east.heard 2.879111427s
eu-east.peer "node 0"
eu-east.round 2
eu-east.waiting false
eu-west.heard 2.867839590s
eu-west.peer "node 3"
eu-west.round 2
eu-west.waiting false
us-east.heard 1.666659172s
us-east.peer "node 1"
us-east.round 2
us-east.waiting false
```

The first line is the step as the file has it. Below it is the state, one field per line. `eu-east.round` is the `round` field of `eu-east`.

Since the file holds no states, `inspect` runs the simulation again from the seed on the first line. It compares every step with the file before it shows anything. If they differ, it stops and shows where:

```console
$ sed 's/in round 1/in round 9/' run.trace > edited.trace
$ chronoloop inspect edited.trace --step 0
chronoloop: the replay diverged at line 2
  recorded: 0.941245535s 66edefcab06b5b6ee33404a5dec6d190db5b571b3125fb320af15068d797c3c1 us-east heard from node 1 in round 9
  replayed: 0.941245535s 66edefcab06b5b6ee33404a5dec6d190db5b571b3125fb320af15068d797c3c1 us-east heard from node 1 in round 1
```

`diff` and `fork` make the same check. This is also how you would notice that a change to the code has changed the run.

## Compare two steps

`diff` shows what changed between two steps:

```console
$ chronoloop diff run.trace 6 7
step 6 -> step 7
~ eu-east.heard 1.138135063s -> 2.879111427s
~ eu-east.round 1 -> 2
```

One node heard a message, and two of its fields changed. The other two fields of `eu-east`, and all of the other nodes, stayed the same and are not listed.

A line starts with `~` for a changed field, `+` for something added and `-` for something removed. A whole resource that appears is a single line, with its hash:

```console
$ chronoloop diff run.trace 0 1
step 0 -> step 1
+ eu-east 19dbe906489a690755f4940f6df1f89e23bcab45e29f97aab4c5efa7e0da1f71
$ chronoloop diff run.trace 7 7
step 7 -> step 7
nothing changed
```

The steps can be any distance apart, and in either order.

## Fork a run

`fork` asks: what if chance had gone another way from here on? It runs the trace again, and after the step you name it draws from a different seed.

```console
$ chronoloop fork run.trace --at 8 --seed 99 > forked.trace
$ head -3 forked.trace
chronoloop trace seed 20260919
forked at 3.889674378s to seed 99
step 0 0.941245535s 66edefcab06b5b6ee33404a5dec6d190db5b571b3125fb320af15068d797c3c1 us-east heard from node 1 in round 1
```

The second line is new. It records when the run changed seed, and to what. A forked trace is an ordinary trace, so `inspect` and `diff` read it too:

```console
$ chronoloop inspect forked.trace --step 19
step 19 7.513554596s 5ae515842aa6d84abacd0e7ba9ea2cd55076e749407aa57016c1ca53be951196 us-east heard from node 1 in round 5
ap-south.heard 7.062767797s
ap-south.peer "node 2"
ap-south.round 5
ap-south.waiting false
eu-east.heard 7.484118676s
eu-east.peer "node 0"
eu-east.round 5
eu-east.waiting false
eu-west.heard 6.978430956s
eu-west.peer "node 3"
eu-west.round 5
eu-west.waiting false
us-east.heard 7.513554596s
us-east.peer "node 1"
us-east.round 5
us-east.waiting false
```

Comparing the two files shows where the runs part:

```console
$ tail -n +2 run.trace | cut -c1-28 > run.steps
$ tail -n +3 forked.trace | cut -c1-28 > forked.steps
$ diff run.steps forked.steps
12,20c12,20
< step 11 4.458228093s af01501
< step 12 6.290846412s e71db58
< step 13 6.311724075s cd2aec0
< step 14 6.452657526s e575127
< step 15 6.477326780s e076994
< step 16 7.569637343s 9b539f6
< step 17 7.627301091s f29a726
< step 18 7.686181919s f1509fd
< step 19 7.695492220s 2fc0a34
---
> step 11 4.430723739s 38a0792
> step 12 5.042419501s 15ea696
> step 13 5.510098052s a1fbf89
> step 14 6.088956789s d21b2ed
> step 15 6.116761711s 4ecc918
> step 16 6.978430956s ef0d433
> step 17 7.062767797s e9828aa
> step 18 7.484118676s 998d58e
> step 19 7.513554596s 5ae5158
```

Steps 0 to 8 are the original run, as asked. Steps 9 and 10 are also unchanged, although they come after the fork. The delays that led to them were drawn before it, and a fork changes only what is drawn later.

### How a fork works

A fork is not a run picked up in the middle. A trace does not hold the tasks, timers and messages that would take. Instead, the run starts again from the beginning with its own seed. Once the clock is **past** the instant of the step, every random draw comes from the new seed. Draws made exactly at that instant still come from the old one.

Two things follow:

- Everything up to the step is the original run itself, not an approximation of it.
- If a later step happened at the same instant, it is kept as well.

Forking to the seed the run already has changes nothing. The only difference is the line that records the fork:

```console
$ chronoloop fork run.trace --at 8 --seed 20260919 > same.trace
$ diff run.trace same.trace
1a2
> forked at 3.889674378s to seed 20260919
```

A run can be forked once. A forked trace is refused:

```console
$ chronoloop fork forked.trace --at 3 --seed 5
chronoloop: the trace forked at 3.889674378s to seed 99 already, and a run carries one fork
```

## With your own system

These commands work only with `ring`. For a failure of `quorum` or `reconciler`, [`explain`](commands.md#explain) shows the failing step in the same form. In the library, `diff::list` and `diff::diff` work with the trace and states of any system. Forking takes some support from the system itself, which `ring::forked` shows how to write. See [Using your own system](library.md).
