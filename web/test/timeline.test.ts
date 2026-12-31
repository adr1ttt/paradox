import { describe, expect, it } from "vitest";
import { MS } from "../src/format";
import { Timeline } from "../src/timeline";
import { fakeEngine } from "./fake-engine";

const recording = fakeEngine.record(fakeEngine.generate(7, "unsyncedVote"));
const timeline = new Timeline(recording);

describe("Timeline", () => {
  it("finds the state of a server between two changes", () => {
    expect(timeline.frameAt(0, 0).status).toBe("up");
    expect(timeline.frameAt(0, 500 * MS).status).toBe("down");
    expect(timeline.frameAt(0, 899 * MS).status).toBe("down");
    expect(timeline.frameAt(0, 950 * MS).status).toBe("up");
  });

  it("finds the same flights as a full search", () => {
    for (let t = 0; t < recording.scenario.duration; t += 17 * MS) {
      const expected = recording.flights.filter((flight) => flight.sent <= t && flight.arrives >= t);
      expect([...timeline.flightsBetween(t, t)]).toEqual(expected);
    }
  });

  it("steps through every moment once in both directions", () => {
    const forward = [0];
    for (let t = timeline.momentAfter(0); t !== null; t = timeline.momentAfter(t)) forward.push(t);
    const backward = [recording.scenario.duration];
    for (let t = timeline.momentBefore(backward[0]); t !== null; t = timeline.momentBefore(t)) backward.unshift(t);
    expect(forward).toEqual(timeline.moments);
    expect(backward).toEqual(timeline.moments);
    expect(forward).toContain(recording.violation?.at);
  });
});
