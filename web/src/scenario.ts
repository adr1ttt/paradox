// Edits to a scenario. Each one leaves everything up to `t` as it was, so the
// recording of the new scenario has the same past and playback can continue.

import { MS, SECOND } from "./format";
import type { Action, BugId, Fault, FaultKind, Op, Scenario, Time } from "./types";

/** End of a fault that nobody has healed yet. */
export const UNTIL_HEALED: Time = 3_600 * SECOND;

/** Leaves time for the first election. */
const FIRST_REQUEST = 400 * MS;
const WORKLOAD_GAP = 180 * MS;

export function freshScenario(seed: number, bug: BugId | null): Scenario {
  const empty: Scenario = { seed, nodes: 5, clients: 2, duration: 0, bug, ops: [], faults: [] };
  return extend(empty, 0, 3 * SECOND);
}

/** Forgets everything that was planned after `t`. */
export function branch(scenario: Scenario, t: Time): Scenario {
  return {
    ...scenario,
    ops: scenario.ops.filter((op) => op.at <= t),
    faults: scenario.faults.filter((fault) => fault.at <= t),
  };
}

export function isActive(fault: Fault, t: Time): boolean {
  return fault.at <= t && t < fault.until;
}

export function addFaults(scenario: Scenario, t: Time, kinds: FaultKind[]): Scenario {
  const at = Math.floor(t) + 1;
  const added = kinds.map((kind) => ({ at, until: UNTIL_HEALED, kind }));
  return { ...scenario, faults: [...scenario.faults, ...added] };
}

/** Ends every active fault that `matches`. */
export function heal(scenario: Scenario, t: Time, matches: (kind: FaultKind) => boolean): Scenario {
  const until = Math.floor(t) + 1;
  const faults = scenario.faults.map((fault) =>
    isActive(fault, t) && matches(fault.kind) ? { ...fault, until } : fault,
  );
  return { ...scenario, faults };
}

export function addOp(scenario: Scenario, t: Time, client: number, key: number, action: Action): Scenario {
  const op: Op = { at: Math.floor(t) + 1, client, key, action };
  return { ...scenario, ops: [...scenario.ops, op] };
}

/** Values are never reused, so that each one can be traced back to its write. */
export function nextValue(scenario: Scenario): number {
  return scenario.ops.reduce((max, { action }) => ("value" in action ? Math.max(max, action.value) : max), 0) + 1;
}

/**
 * Makes the run last until `duration` and gives the clients something to do
 * after `from`.
 */
export function extend(scenario: Scenario, from: Time, duration: Time): Scenario {
  const ops = [...scenario.ops];
  let value = nextValue(scenario);
  const last = ops.at(-1)?.at ?? FIRST_REQUEST - WORKLOAD_GAP;
  for (let at = Math.floor(Math.max(last, from)) + WORKLOAD_GAP; at < duration; at += WORKLOAD_GAP) {
    const turn = ops.length;
    ops.push({
      at,
      client: turn % scenario.clients,
      key: turn % 4 < 2 ? 0 : 1,
      action: turn % 3 === 2 ? { type: "get" } : { type: turn % 5 === 1 ? "append" : "put", value: value++ },
    });
  }
  return { ...scenario, duration, ops };
}
