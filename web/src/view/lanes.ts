import type { FaultKind } from "../types";

export const AXIS = 24;
const CLIENT_LANE = 24;
export const OVERVIEW = 22;

export interface Lanes {
  servers: number;
  clients: number;
  height: number;
  serverHeight: number;
  centre(node: number): number;
}

/** Where each machine sits in the diagram: servers first, then clients. */
export function layLanes(servers: number, clients: number, compact: boolean): Lanes {
  const serverHeight = compact ? 34 : 40;
  const serversEnd = AXIS + servers * serverHeight;
  const height = serversEnd + clients * CLIENT_LANE + 8 + OVERVIEW;
  return {
    servers,
    clients,
    height,
    serverHeight,
    centre: (node) =>
      node < servers ? AXIS + (node + 0.5) * serverHeight : serversEnd + (node - servers + 0.5) * CLIENT_LANE,
  };
}

/** The servers whose lanes a fault is drawn on, and its label there. */
export function faultLanes(kind: FaultKind, servers: number): { nodes: number[]; label: string } {
  switch (kind.type) {
    case "crash":
      return { nodes: [kind.node], label: "down" };
    case "pause":
      return { nodes: [kind.node], label: "frozen" };
    case "partition": {
      const others = Array.from({ length: servers }, (_, id) => id).filter((id) => !kind.side.includes(id));
      return { nodes: kind.side.length <= others.length ? kind.side : others, label: "cut off" };
    }
    case "cut":
      return { nodes: [kind.from], label: `can't reach S${kind.to + 1}` };
    case "slow":
      return { nodes: [kind.from], label: `slow to S${kind.to + 1}` };
    case "flaky":
      return { nodes: [], label: "flaky network" };
    case "clock":
      return { nodes: [kind.node], label: kind.permille < 1000 ? "slow clock" : "fast clock" };
  }
}
