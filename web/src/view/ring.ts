import type { NodeId } from "../types";

export interface Point {
  x: number;
  y: number;
}

/** Centres of the machines on the stage, and the size of a server's box. */
export interface Ring {
  servers: Point[];
  clients: Point[];
  box: { width: number; height: number };
}

export function layRing(width: number, height: number, servers: number, clients: number): Ring {
  const compact = width < 600;
  const box = compact ? { width: 112, height: 76 } : { width: 184, height: 92 };
  // Clients stand to the left of the ring, or above it when space is tight.
  const left = compact ? 0 : 120;
  const top = compact ? 56 : 0;
  const centre = { x: left + (width - left) / 2, y: top + (height - top) / 2 };
  const radius = {
    x: Math.min((width - left - box.width) / 2 - 8, 320),
    y: (height - top - box.height) / 2 - 8,
  };
  const spots = Array.from({ length: servers }, (_, i) => {
    const angle = (i / servers) * Math.PI * 2 - Math.PI / 2;
    return { x: Math.cos(angle) * radius.x, y: Math.sin(angle) * radius.y };
  });
  // An odd ring doesn't reach as far down as it does up.
  const sag = (radius.y - Math.max(...spots.map((spot) => spot.y))) / 2;
  return {
    box,
    servers: spots.map((spot) => ({ x: centre.x + spot.x, y: centre.y + spot.y + sag })),
    clients: Array.from({ length: clients }, (_, i) =>
      compact
        ? { x: ((i + 0.5) / clients) * width, y: 26 }
        : { x: 58, y: height / 2 + (i - (clients - 1) / 2) * 72 },
    ),
  };
}

/** Servers on the smaller side of the line through `a` and `b`. */
export function splitByLine(servers: Point[], a: Point, b: Point): NodeId[] {
  const ids = servers.map((_, id) => id);
  const left = ids.filter((id) => (b.x - a.x) * (servers[id].y - a.y) - (b.y - a.y) * (servers[id].x - a.x) > 0);
  return left.length * 2 <= servers.length ? left : ids.filter((id) => !left.includes(id));
}
