// Scenarios also arrive from links and files, and the engine trusts its input.

import { SECOND } from "./format";
import { UNTIL_HEALED } from "./scenario";
import type { Scenario } from "./types";

const LIMITS = { nodes: 7, clients: 6, events: 500, keys: 8, duration: 60 * SECOND };

export function isScenario(input: unknown): input is Scenario {
  if (!isRecord(input)) return false;
  const { seed, nodes, clients, duration, bug, ops, faults } = input;
  return (
    isWhole(seed, Number.MAX_SAFE_INTEGER) &&
    isWhole(nodes, LIMITS.nodes) && nodes > 0 &&
    isWhole(clients, LIMITS.clients) &&
    isWhole(duration, LIMITS.duration) &&
    (bug === null || typeof bug === "string") &&
    isListOf(ops, (op) => isOp(op, clients)) &&
    isListOf(faults, (fault) => isFault(fault, nodes, nodes + clients))
  );
}

function isOp(op: Record<string, unknown>, clients: number): boolean {
  const { at, client, key, action } = op;
  if (!isTime(at) || !isWhole(client, clients - 1) || !isWhole(key, LIMITS.keys - 1) || !isRecord(action)) return false;
  return action.type === "get" || ((action.type === "put" || action.type === "append") && isWhole(action.value, 2 ** 32 - 1));
}

function isFault(fault: Record<string, unknown>, nodes: number, machines: number): boolean {
  const { at, until, kind } = fault;
  if (!isTime(at) || !isTime(until) || !isRecord(kind)) return false;
  const isServer = (id: unknown) => isWhole(id, nodes - 1);
  const isMachine = (id: unknown) => isWhole(id, machines - 1);
  switch (kind.type) {
    case "crash":
    case "pause":
      return isServer(kind.node);
    case "partition":
      return Array.isArray(kind.side) && kind.side.every(isServer);
    case "cut":
      return isMachine(kind.from) && isMachine(kind.to);
    case "slow":
      return isMachine(kind.from) && isMachine(kind.to) && isTime(kind.extra);
    case "flaky":
      return isWhole(kind.drop, 100) && isWhole(kind.duplicate, 100);
    case "clock":
      return isServer(kind.node) && isWhole(kind.permille, 100_000);
    default:
      return false;
  }
}

function isRecord(input: unknown): input is Record<string, unknown> {
  return typeof input === "object" && input !== null;
}

function isListOf(input: unknown, check: (item: Record<string, unknown>) => boolean): boolean {
  return Array.isArray(input) && input.length <= LIMITS.events && input.every((item) => isRecord(item) && check(item));
}

function isWhole(input: unknown, max: number): input is number {
  return Number.isInteger(input) && (input as number) >= 0 && (input as number) <= max;
}

const isTime = (input: unknown) => isWhole(input, UNTIL_HEALED);
