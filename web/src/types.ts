// Mirrors crates/model. Times are microseconds of virtual time.

export type Time = number;
export type NodeId = number;

export type BugId =
  | "unsyncedVote" | "ackBeforeSync" | "staleLogVote" | "commitOldTerm"
  | "shortQuorum" | "keepConflict" | "eagerTruncate" | "localRead"
  | "trustedLease" | "doubleApply" | "forgetfulSnapshot" | "blindCommit";

export interface BugInfo {
  id: BugId;
  title: string;
  mistake: string;
  consequence: string;
}

export type Action =
  | { type: "get" }
  | { type: "put"; value: number }
  | { type: "append"; value: number };

export interface Op {
  at: Time;
  /** 0-based client number. Its node id is `scenario.nodes + client`. */
  client: number;
  key: number;
  action: Action;
}

export type FaultKind =
  | { type: "crash"; node: NodeId }
  | { type: "pause"; node: NodeId }
  | { type: "partition"; side: NodeId[] }
  | { type: "cut"; from: NodeId; to: NodeId }
  | { type: "slow"; from: NodeId; to: NodeId; extra: Time }
  | { type: "flaky"; drop: number; duplicate: number }
  | { type: "clock"; node: NodeId; permille: number };

export interface Fault {
  at: Time;
  until: Time;
  kind: FaultKind;
}

export interface Scenario {
  seed: number;
  nodes: number;
  clients: number;
  duration: Time;
  bug: BugId | null;
  ops: Op[];
  faults: Fault[];
}

export type Status = "up" | "down" | "paused";
export type Role = "follower" | "candidate" | "leader";

export interface LogCell {
  index: number;
  term: number;
  key: number | null;
  action: Action | null;
}

export interface NodeFrame {
  at: Time;
  node: NodeId;
  status: Status;
  role: Role;
  term: number;
  votedFor: NodeId | null;
  commit: number;
  applied: number;
  snapshot: number;
  log: LogCell[];
  store: { key: number; value: number[] }[];
}

export type MsgKind =
  | "voteRequest" | "voteReply" | "append" | "heartbeat" | "appendReply"
  | "snapshot" | "snapshotReply" | "clientRequest" | "clientReply";

export type Fate = "delivered" | "lost" | "blocked" | "dead" | "inFlight";

export interface Flight {
  from: NodeId;
  to: NodeId;
  sent: Time;
  arrives: Time;
  fate: Fate;
  kind: MsgKind;
  term: number;
  ok: boolean;
}

export interface OpRecord {
  op: number;
  client: number;
  key: number;
  action: Action;
  invoked: Time;
  returned: Time | null;
  value: number[];
}

export type Rule =
  | "electionSafety" | "leaderCompleteness" | "stateMachineSafety" | "linearizability";

export interface Violation {
  at: Time;
  rule: Rule;
  nodes: NodeId[];
  term: number | null;
  index: number | null;
  ops: number[];
  message: string;
}

export interface Recording {
  scenario: Scenario;
  frames: NodeFrame[];
  flights: Flight[];
  history: OpRecord[];
  violation: Violation | null;
}

export interface HuntResult {
  /** Runs done by this call, including the failing one. */
  runs: number;
  found: Scenario | null;
  violation: Violation | null;
}

export interface ShrinkStep {
  /** What was just removed or simplified, as a short sentence. */
  change: string;
  /** Total runs so far. */
  runs: number;
  scenario: Scenario;
}

/** What the WebAssembly module offers. Every call is pure and synchronous. */
export interface Engine {
  bugs(): BugInfo[];
  record(scenario: Scenario): Recording;
  generate(seed: number, bug: BugId | null): Scenario;
  hunt(bug: BugId | null, firstSeed: number, runs: number): HuntResult;
  shrinker(scenario: Scenario): {
    /** Tries up to `runs` runs. Returns a step if the scenario got smaller. */
    advance(runs: number): ShrinkStep | null;
    done(): boolean;
    best(): Scenario;
    free(): void;
  };
}
