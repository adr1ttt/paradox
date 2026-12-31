import type { Flight, NodeFrame, NodeId, OpRecord, Recording, Time } from "./types";

/** Fast answers to "what was true at time t" for one recording. */
export class Timeline {
  /** Moments worth stopping at when stepping through the run. */
  readonly moments: Time[];
  private readonly frames: NodeFrame[][];
  private readonly longestFlight: Time;

  constructor(readonly recording: Recording) {
    const { scenario, frames, flights, history, violation } = recording;
    this.frames = Array.from({ length: scenario.nodes }, () => []);
    for (const frame of frames) this.frames[frame.node].push(frame);
    this.longestFlight = flights.reduce((max, flight) => Math.max(max, flight.arrives - flight.sent), 0);

    const moments = new Set<Time>([0, scenario.duration]);
    for (const frame of frames) moments.add(frame.at);
    for (const fault of scenario.faults) moments.add(fault.at).add(fault.until);
    for (const op of history) moments.add(op.invoked).add(op.returned ?? op.invoked);
    if (violation) moments.add(violation.at);
    this.moments = [...moments].filter((t) => t <= scenario.duration).sort((a, b) => a - b);
  }

  framesOf(node: NodeId): NodeFrame[] {
    return this.frames[node];
  }

  frameAt(node: NodeId, t: Time): NodeFrame {
    const frames = this.frames[node];
    return frames[Math.max(0, firstAfter(frames, t, (frame) => frame.at) - 1)];
  }

  /** Flights that were in the air at some point between `from` and `to`. */
  *flightsBetween(from: Time, to: Time): Generator<Flight> {
    const { flights } = this.recording;
    let i = firstAfter(flights, from - this.longestFlight - 1, (flight) => flight.sent);
    for (; i < flights.length && flights[i].sent <= to; i++) {
      if (flights[i].arrives >= from) yield flights[i];
    }
  }

  /** What each client was waiting for, or the last thing it finished. */
  clientAt(client: number, t: Time): OpRecord | null {
    return this.recording.history.findLast((op) => op.client === client && op.invoked <= t) ?? null;
  }

  momentAfter(t: Time): Time | null {
    return this.moments[firstAfter(this.moments, t, (m) => m)] ?? null;
  }

  momentBefore(t: Time): Time | null {
    let i = firstAfter(this.moments, t, (m) => m) - 1;
    if (this.moments[i] === t) i--;
    return this.moments[i] ?? null;
  }
}

/** Index of the first item later than `t` in a list sorted by time. */
export function firstAfter<T>(items: readonly T[], t: Time, timeOf: (item: T) => Time): number {
  let low = 0;
  let high = items.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (timeOf(items[middle]) <= t) low = middle + 1;
    else high = middle;
  }
  return low;
}
