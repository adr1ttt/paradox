import type { Action, NodeId, Time } from "./types";

export const MS = 1_000;
export const SECOND = 1_000_000;

const KEYS = ["x", "y", "z", "w"];

export const serverName = (node: NodeId) => `S${node + 1}`;
export const clientName = (client: number) => `C${client + 1}`;
export const keyName = (key: number) => KEYS[key] ?? `k${key}`;

export function nodeName(node: NodeId, servers: number): string {
  return node < servers ? serverName(node) : clientName(node - servers);
}

export function seconds(t: Time, digits = 3): string {
  return `${(t / SECOND).toFixed(digits)} s`;
}

export function duration(t: Time): string {
  if (t < MS) return `${Math.round(t)} µs`;
  if (t < SECOND) return `${Math.round(t / MS)} ms`;
  return `${Number((t / SECOND).toFixed(2))} s`;
}

/** "S1", "S1 and S2", "S1, S2 and S3". */
export function listed(names: string[]): string {
  if (names.length < 2) return names.join("");
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

export function count(n: number, one: string, many = `${one}s`): string {
  return `${n.toLocaleString("en")} ${n === 1 ? one : many}`;
}

/** Short enough for a lane of the diagram. */
export function shortAction(key: number, action: Action): string {
  switch (action.type) {
    case "get":
      return `${keyName(key)}?`;
    case "put":
      return `${keyName(key)} = ${action.value}`;
    case "append":
      return `${keyName(key)} + ${action.value}`;
  }
}

export function listValue(value: number[]): string {
  return value.length === 0 ? "empty" : value.join(" ");
}
