import { describe, expect, it } from "vitest";
import { fromHash, parseScenario, toHash } from "../src/share";
import { fakeEngine } from "./fake-engine";

const scenario = fakeEngine.generate(2 ** 40 + 3, "unsyncedVote");

describe("sharing", () => {
  it("brings a scenario back from a link", async () => {
    const hash = await toHash(scenario);
    expect(hash).toMatch(/^#s=[\w-]+$/);
    expect(hash.length).toBeLessThan(700);
    expect(await fromHash(hash)).toEqual(scenario);
  });

  it("ignores broken links", async () => {
    for (const hash of ["", "#", "#s=", "#s=%%%", "#s=AAAA", "#other"]) expect(await fromHash(hash)).toBeNull();
  });

  it("rejects scenarios that the engine can't run", () => {
    const wrong = [
      { ...scenario, nodes: 200 },
      { ...scenario, seed: -1 },
      { ...scenario, duration: 1e12 },
      { ...scenario, faults: [{ at: 0, until: 5, kind: { type: "crash", node: 5 } }] },
      { ...scenario, faults: [{ at: 0, until: 5, kind: { type: "meteor" } }] },
      { ...scenario, ops: [{ at: 0, client: 2, key: 0, action: { type: "get" } }] },
    ];
    for (const input of wrong) expect(parseScenario(JSON.stringify(input))).toBeNull();
    expect(parseScenario("not json")).toBeNull();
  });
});
