import { MS } from "../src/format";
import { activeFaults, isBlocked } from "../src/network";
import type { Engine, Flight, NodeFrame, Recording, Scenario, Time } from "../src/types";

const HOP = 9 * MS;
const HEARTBEAT = 50 * MS;
const PATIENCE = 220 * MS;

/**
 * Stands in for the simulator. It plays a cluster in which the next healthy
 * server takes over when the leader goes silent, which is enough to draw.
 */
export const fakeEngine: Engine = {
  bugs: () => [{ id: "unsyncedVote", title: "Forgotten vote", mistake: "It votes too early.", consequence: "It can vote twice." }],
  record,
  generate: (seed) => failing(seed),
  hunt(bug, firstSeed, runs) {
    const target = 400;
    const found = bug !== null && firstSeed % 1000 >= target ? failing(firstSeed) : null;
    return { runs: found ? 1 : runs, found, violation: null };
  },
  shrinker(scenario) {
    let current = scenario;
    let runs = 0;
    return {
      advance() {
        runs += 7;
        current = { ...current, ops: current.ops.slice(0, -4) };
        return { change: "Removed 4 requests", runs, scenario: current };
      },
      done: () => current.ops.length === 0,
      best: () => current,
      free() {},
    };
  },
};

function failing(seed: number): Scenario {
  return {
    seed,
    nodes: 5,
    clients: 2,
    duration: 1_400 * MS,
    bug: "unsyncedVote",
    ops: Array.from({ length: 12 }, (_, i) => ({
      at: (380 + i * 80) * MS,
      client: i % 2,
      key: i % 2,
      action: { type: "append" as const, value: i + 1 },
    })),
    faults: [
      { at: 500 * MS, until: 900 * MS, kind: { type: "crash", node: 0 } },
      { at: 950 * MS, until: 1_300 * MS, kind: { type: "partition", side: [1, 2] } },
    ],
  };
}

function record(scenario: Scenario): Recording {
  const frames: NodeFrame[] = Array.from({ length: scenario.nodes }, (_, node) => ({
    at: 0, node, status: "up", role: "follower", term: 0, votedFor: null, commit: 0, applied: 0, snapshot: 0, log: [], store: [],
  }));
  const flights: Flight[] = [];
  const recording: Recording = { scenario, frames, flights, history: [], violation: null };
  const latest = [...frames];
  const change = (at: Time, node: number, next: Partial<NodeFrame>) => {
    latest[node] = { ...latest[node], ...next, at };
    frames.push(latest[node]);
  };
  const send = (sent: Time, from: number, to: number, kind: Flight["kind"], term: number) => {
    const cut = isBlocked(activeFaults(scenario, sent), from, to, scenario.nodes);
    flights.push({ from, to, sent, arrives: sent + HOP + ((from + to) % 3) * MS, fate: cut ? "blocked" : "delivered", kind, term, ok: true });
  };
  const others = (node: number) => latest.map((frame) => frame.node).filter((id) => id !== node);

  let leader = -1;
  let term = 0;
  let silentSince = 0;
  let ops = scenario.ops;
  for (let t = 0; t <= scenario.duration; t += 10 * MS) {
    for (const { node, status } of [...latest]) {
      const down = activeFaults(scenario, t).some((kind) => kind.type === "crash" && kind.node === node);
      if (down !== (status === "down")) change(t, node, { status: down ? "down" : "up", role: "follower", store: [] });
      if (down && node === leader) [leader, silentSince] = [-1, t];
    }
    if (leader < 0 && t - silentSince > PATIENCE) {
      leader = latest.findIndex((frame) => frame.status === "up" && frame.node >= term % scenario.nodes);
      if (leader < 0) continue;
      term++;
      for (const node of others(leader)) send(t - 20 * MS, leader, node, "voteRequest", term);
      change(t, leader, { role: "leader", term });
    }
    if (leader < 0) continue;
    if (t % HEARTBEAT === 0) {
      for (const node of others(leader)) {
        send(t, leader, node, "heartbeat", term);
        if (latest[node].term !== term && latest[node].status === "up") change(t + HOP, node, { term });
      }
    }
    for (const op of ops.filter(({ at }) => at <= t)) {
      const index = latest[leader].log.length + 1;
      const log = [...latest[leader].log, { index, term, key: op.key, action: op.action }];
      const machine = scenario.nodes + op.client;
      send(t, machine, leader, "clientRequest", 0);
      for (const node of others(leader)) send(t + HOP, leader, node, "append", term);
      for (const { node, status } of [...latest]) {
        if (status === "up") change(t + HOP * 2, node, { log, commit: index, applied: index, store: [{ key: 0, value: [index] }] });
      }
      send(t + HOP * 3, leader, machine, "clientReply", 0);
      recording.history.push({ op: scenario.ops.indexOf(op), client: op.client, key: op.key, action: op.action, invoked: t, returned: t + HOP * 4, value: [] });
    }
    ops = ops.filter(({ at }) => at > t);
  }
  frames.sort((a, b) => a.at - b.at);
  flights.sort((a, b) => a.sent - b.sent);
  if (scenario.bug && scenario.faults.length > 1 && scenario.duration > 1_100 * MS) {
    recording.violation = { at: 1_100 * MS, rule: "electionSafety", nodes: [1, 3], term: 2, index: null, ops: [], message: "S2 and S4 both won term 2." };
  }
  return recording;
}
