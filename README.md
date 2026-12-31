# Paradox

Paradox finds bugs in distributed systems that almost never happen, and replays them exactly every time.

It runs a cluster of servers inside a simulated world, then crashes machines, cuts networks, delays messages and skews clocks across thousands of runs. When the servers lose data or disagree, it cuts the failure down to the few events that caused it. The cluster runs [Raft](https://raft.github.io/raft.pdf), the algorithm that etcd, Consul and CockroachDB use to keep copies of data in agreement.

![Five servers, two of which both became leader in term 2. Below them, a timeline of every message that led there.](docs/paradox.png)

In the picture, two servers both won the same election, which Raft promises can never happen. One missing disk sync and three short crashes are enough. The page lets you drag the timeline back to see how, break the cluster yourself, or plant one of twelve mistakes and hunt for it. All of it runs in the browser.

## Results

Twelve bugs were planted in the Raft code one at a time. Paradox hunted for each of them 25 times from fresh random seeds, and found it every time.

| Planted bug | Found | Median runs to find | Worst case | Median time | Events before and after shrinking |
| --- | --: | --: | --: | --: | --: |
| A vote is given before it is on disk | 25/25 | 4,385 | 28,413 | 1.6 s | 66 to 7 |
| Data is confirmed before it is on disk | 25/25 | 56 | 181 | 19 ms | 70 to 6 |
| Votes ignore how complete a log is | 25/25 | 1 | 5 | <1 ms | 65 to 2 |
| Old entries are committed by counting (Figure 8 in the paper) | 25/25 | 5,547 | 32,796 | 1.9 s | 79 to 22 |
| Half of the servers count as a majority | 25/25 | 4 | 8 | 1 ms | 59 to 3 |
| Conflicting entries are kept | 25/25 | 5 | 26 | 2 ms | 70 to 3 |
| Late messages cut the log short | 25/25 | 56 | 268 | 22 ms | 72 to 8 |
| Reads skip the leadership check | 25/25 | 14 | 64 | 5 ms | 74 to 6 |
| Leases trust the local clock | 25/25 | 24,676 | 143,095 | 8.5 s | 66 to 5 |
| Retried requests run twice | 25/25 | 2 | 26 | 1 ms | 60 to 4 |
| Snapshots forget past requests | 25/25 | 221 | 759 | 77 ms | 71 to 14 |
| Followers commit unverified entries | 25/25 | 4 | 18 | 1 ms | 59 to 2 |

With no bug planted, 1,000,000 runs broke no rule. They cover 1,665 hours of cluster time in 95 seconds, at 10,500 runs and 17 million events per second.

Each hunt used one thread of a 4-core cloud machine (2.1 GHz Xeon), and the clean runs used all four. Runs are deterministic, so `paradox bench --hunts 25 --clean-runs 1000000` gives the same counts anywhere. Only the times differ. The raw data is in [docs/results.json](docs/results.json).

The random fault generator was tuned while looking at how fast some of these bugs were found. The measurements use a separate range of seeds, and the generator never knows which bug is planted, but the numbers say more about these twelve bugs than about bugs nobody has thought of.

## Try it

You need [Rust](https://rustup.rs).

```sh
cargo run --release -p cli -- bugs                            # what can be planted
cargo run --release -p cli -- hunt --bug local-read           # find it and shrink it
cargo run --release -p cli -- replay examples/figure-8.json   # run a saved failure 100 times
```

For the page you also need Node 22 and the WebAssembly tools.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.131
cd web
npm install
npm run wasm
npm run dev
```

Tests: `cargo test --release` for the engine, and `npm test` and `npm run smoke` in `web/` for the page. The smoke test needs a build and Chromium.

## How it works

1. **One input decides everything.** A scenario holds a seed, the client requests and the faults. Time, randomness, network, disks and clocks all come from the simulator, so the same scenario always gives the same run.
2. **Rules are checked during the run.** At most one leader per term, no committed entry lost, no two servers applying different entries, and clients that always see one up-to-date copy of the data.
3. **Failures shrink.** Paradox keeps removing faults and requests, shortening what is left and running it again, for as long as the same rule still breaks.

| Crate | Job |
| --- | --- |
| `model` | Scenarios, recordings and the list of bugs |
| `sim` | Virtual time, network, disks, clocks and faults. Knows nothing about Raft |
| `raft` | Elections, replication, snapshots, linearizable reads and the planted bugs |
| `check` | Safety rules and the linearizability checker |
| `cluster` | Runs a scenario with all of the above |
| `explore` | Generates scenarios, hunts and shrinks |
| `cli`, `wasm` | The command line and the bindings for the page |

[docs/design.md](docs/design.md) explains the choices behind these parts and what Paradox can't do.
