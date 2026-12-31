# Design

## Randomness has an address

The usual way to make a simulation repeatable is one seeded random stream. That breaks shrinking: remove one fault, and every later draw shifts by one, so the rest of the run becomes a different run.

Paradox has no stream. Each draw is a hash of the seed and of where and when it happens: which link, at which microsecond, for which purpose. Remove a fault, and whatever it didn't touch keeps its luck. This is `Dice` in `crates/sim/src/rand.rs`.

It has a second benefit. Nothing in a run depends on the future, so adding a fault at one moment can't change anything before it. The page builds on that. When you crash a server, it adds a fault to the scenario and runs it again from the start, and the past stays as it was. Rewinding needs no saved states. A test in `crates/explore/tests/cluster.rs` checks this property.

## Faults carry their own end

A crash is one fault with a start and an end, not a "crash" and a "restart" event. The shrinker can remove any fault without leaving a server down for good.

## A crash really forgets

The kernel throws the process away and builds a new one that can only read its disk. Code that forgets to save something can't get away with it. The disk has a write cache, and a crash keeps a random part of what was not synced. The two bugs about missing syncs live there.

## The rules

Three rules look inside the servers while the run goes on:

- **Election safety:** at most one leader in each term.
- **Leader completeness:** a new leader has every entry committed in earlier terms.
- **State machine safety:** no two servers apply different entries at the same position.

The fourth looks only at what clients asked and were told. The history must be **linearizable**: there must be some order of the requests, each taking effect between its start and its answer, that explains every answer. The checker walks through time and keeps every explanation that still fits, as in Wing and Gong's search with Lowe's improvements. Keys are independent, so each is checked alone. A request that never got an answer may have happened at any later time, or never.

If a history has more than 50,000 possible explanations at one moment, the checker gives up and calls it fine. Missing a bug is better than reporting one that isn't there.

## Finding rare bugs

Turning on every kind of fault at once hides bugs, because the cluster spends the whole run without a leader. Each scenario picks one to five kinds of incident and leaves out the rest. This is known as swarm testing. Incidents look like real ones, such as rolling restarts, partitions that move, or one machine with several problems at once.

## Shrinking

Delta debugging removes faults and requests in halves, then quarters, down to single items. Other passes then drop servers and clients, shorten and weaken faults, simplify requests and round times. The passes repeat until a full round changes nothing. At that point no single fault or request can be removed. A smaller scenario may still exist if two have to go at the same time.

A candidate counts only if it breaks the same rule. Without that, a rare failure can turn into a common one on the way down.

## Choices inside Raft

- **Reads** don't go through the log. The leader notes its commit position, confirms with a round of heartbeats that it still leads, and then answers.
- **Retries** are safe because each client numbers its requests and servers remember the last number that ran. That memory is part of the snapshot.
- **Append messages carry one entry each.** Real systems send batches. Small messages expose the states in between, where the Figure 8 bug lives.
- **Every bug is one condition** next to the correct code. Search for `Bug::` in `crates/raft`.

## Limits

- It tests this Raft implementation, not etcd or any other real program. To test other code, it has to be written against the `Process` trait.
- A million clean runs are evidence, not a proof.
- The rules are about safety. A cluster that stops making progress breaks none of them.
- Each event is handled in one go, so there are no bugs between threads inside a server.
- Disks lose writes in a crash but never return damaged data.
- The set of servers is fixed. Raft's membership changes are not implemented.
