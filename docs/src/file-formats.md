# File formats

chronoloop reads and writes four kinds of file. All of them are plain text with one record on each line, and the first line says which kind it is.

| File | First line | Written by | Read by |
|---|---|---|---|
| [Recording](#recording) | `chronoloop history seed <seed>` | `run` | `replay` |
| [Trace](#trace) | `chronoloop trace seed <seed>` | `trace`, `fork` | `inspect`, `diff`, `fork` |
| [Fault schedule](#fault-schedule) | `chronoloop faults` | you | `sweep`, `check`, `shrink` |
| [Repro](#repro) | `chronoloop repro <system> seed <seed>` | `shrink`, `corner` | `reproduce`, `explain` |

In the library, these are `Recording`, `Trace`, `FaultSchedule` and `Repro`. Each writes itself with `Display` and reads back with `FromStr`.

## Rules for every file

Readers are strict. They refuse text that chronoloop would not have written, rather than guess at what it meant:

- **Numbers** are digits only, with no sign. Leading zeros are accepted.
- **Instants** are seconds, a dot, exactly nine digits, and `s`: `15.000000001s`.
- **Spacing** is exact. Extra spaces, blank lines and comments are errors.
- **Lines** may end in `\n` or `\r\n`. The last line may leave its ending out.
- **Encoding** is UTF-8.

An error says where the problem is. Lines are counted from 1, and the first line is line 1:

```sh
cat > wrong.faults <<'EOF'
chronoloop faults
partition on node 0 -> node 1 from 0.000000000s until 5s
EOF
```

```console
$ chronoloop check --seed 1 --faults wrong.faults
chronoloop: line 2: expected an instant written as seconds and 9 digits of nanoseconds, such as 1.500000000s
```

## Recording

What happened in a run, and when.

```console
$ chronoloop run --seed 7
chronoloop history seed 7
1.975247157s ping sent
2.007318657s ping received
2.498013357s pong sent
2.536081962s pong received
```

```text
chronoloop history seed <seed>
<instant> <message>
...
```

A message runs to the end of its line and cannot contain a line break. The seed is all that is needed to run it again.

## Trace

What happened, and the name of the state after each step.

```console
$ chronoloop trace --seed 20260919 > run.trace
$ chronoloop fork run.trace --at 7 --seed 99 > forked.trace
$ head -3 forked.trace
chronoloop trace seed 20260919
forked at 2.879111427s to seed 99
step 0 0.941245535s 66edefcab06b5b6ee33404a5dec6d190db5b571b3125fb320af15068d797c3c1 us-east heard from node 1 in round 1
```

```text
chronoloop trace seed <seed>
forked at <instant> to seed <seed>
step <number> <instant> <state hash> <message>
...
```

- The second line appears only in a trace of a forked run. The first line still names the seed the run began with.
- Steps are numbered from zero with no gaps. A file with a step missing, repeated or out of order is refused.
- The state hash is 64 lowercase hexadecimal digits. The state itself is not in the file.
- The message runs to the end of its line.

## Fault schedule

The faults to inject into a run, in order. This is the one file you write by hand.

```text
chronoloop faults
partition on node <from> -> node <to> from <instant> until <instant>
loss <count> in <trials> on node <from> -> node <to> from <instant> until <instant>
...
```

- `partition` stops every message from one node to the other. The opposite direction is not affected.
- `loss` drops messages at the given odds. `1 in 2` drops half of them on average. The count cannot be larger than the trials, and the trials cannot be zero.
- The window includes its first instant and excludes its second. The second cannot be earlier than the first.
- The second instant can be the word `forever`.
- If two faults cover the same link at the same instant, the first in the file applies.
- A node the system does not have is not an error. Such a fault does nothing.
- A file with only the first line is a schedule with no faults.

Nodes are numbered in the order the system adds them:

| System | Nodes |
|---|---|
| `quorum` | 0 is the coordinator, 1 to 5 are the replicas |
| `reconciler` | 0 is the controller, 1 is the API server |
| `replog` | 0 to 2 are the clients, 3 to 7 are the replicas |

## Repro

Everything needed to see a failure again.

```text
chronoloop repro <system> seed <seed>
failed at step <number>: <reason>
<a fault schedule, including its own first line>
```

- The system is `quorum` or `reconciler` in the files that chronoloop's commands write and read. A repro written by your own program has [a name you choose](library.md#save-a-failure), which cannot be empty or contain a line break.
- The second line is the failure to expect. A repro cannot name a run that passed.
- Everything from the third line on is a complete fault schedule. `tail -n +3 bug.repro` gives a file that `--faults` accepts.
- Line numbers in errors count from the top of the repro.

This is the repro from the [tutorial](tutorial.md):

```text
chronoloop repro quorum seed 1
failed at step 14: round 3 lost quorum
chronoloop faults
partition on node 0 -> node 2 from 15.000000000s until 15.000000001s
loss 1 in 2 on node 0 -> node 3 from 15.000000000s until 15.000000001s
partition on node 4 -> node 0 from 15.167253614s until 15.167253615s
```

## State hashes

A state hash is the BLAKE3 hash of a state's contents, written in a fixed form. A state is a tree. Its **leaves** are values, and its **branches** are named children. A `World` is a branch of resources, and each resource is a branch of fields.

```text
leaf    0x00, length in bytes, bytes
branch  0x01, number of children, then for each child in order of name:
        length of the name, the name, the child's 32-byte hash
```

Lengths and counts are 64-bit little-endian numbers. A branch contains its children's hashes, not their contents. So a part that did not change keeps its hash, wherever it sits.

A field's value is a leaf that begins with a byte for its kind:

```text
flag     0x00, then 0x00 for false or 0x01 for true
count    0x01, then a 64-bit little-endian number
text     0x02, then UTF-8 text
instant  0x03, then nanoseconds as a 64-bit little-endian number
```

Any change to this encoding would change every hash, and older traces would stop matching.
