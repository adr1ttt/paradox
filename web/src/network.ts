import { isActive } from "./scenario";
import type { FaultKind, NodeId, Scenario, Time } from "./types";

export function activeFaults(scenario: Scenario, t: Time): FaultKind[] {
  return scenario.faults.filter((fault) => isActive(fault, t)).map((fault) => fault.kind);
}

export function blocks(kind: FaultKind, from: NodeId, to: NodeId, servers: number): boolean {
  if (kind.type === "cut") return kind.from === from && kind.to === to;
  if (kind.type !== "partition" || from >= servers || to >= servers) return false;
  return kind.side.includes(from) !== kind.side.includes(to);
}

export function isBlocked(faults: FaultKind[], from: NodeId, to: NodeId, servers: number): boolean {
  return faults.some((kind) => blocks(kind, from, to, servers));
}

/** Whether `kind` separates `node` from the other servers. */
export function isolates(kind: FaultKind, node: NodeId, servers: number): boolean {
  if (kind.type !== "partition") return false;
  const inside = kind.side.includes(node);
  return inside ? kind.side.length === 1 : kind.side.length === servers - 1;
}
