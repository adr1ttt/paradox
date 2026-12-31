import { describe, expect, it } from "vitest";
import { MS } from "../src/format";
import { UNTIL_HEALED } from "../src/scenario";
import { describeFault, tellStory } from "../src/story";
import { Timeline } from "../src/timeline";
import { fakeEngine } from "./fake-engine";

describe("the story of a run", () => {
  it("is told in order and ends with the violation", () => {
    const story = tellStory(new Timeline(fakeEngine.record(fakeEngine.generate(7, "unsyncedVote"))));
    expect(story.map((line) => line.at)).toEqual(story.map((line) => line.at).sort((a, b) => a - b));
    expect(story.at(-1)).toMatchObject({ kind: "violation", text: "Two leaders in one term." });
    expect(story.map((line) => line.text)).toContain("S1 crashes and restarts 400 ms later.");
    expect(story.map((line) => line.text)).toContain("S1 becomes leader for term 1.");
  });

  it("describes each kind of fault", () => {
    const say = (kind: Parameters<typeof describeFault>[0]["kind"], until = 40 * MS) => describeFault({ at: 0, until, kind }, 3);
    expect(say({ type: "crash", node: 0 }, UNTIL_HEALED)).toBe("S1 crashes.");
    expect(say({ type: "partition", side: [0, 1] })).toBe("The network cuts S3 off from the other servers for 40 ms.");
    expect(say({ type: "cut", from: 0, to: 3 })).toBe("Messages from S1 to C1 stop arriving for 40 ms.");
    expect(say({ type: "flaky", drop: 10, duplicate: 5 })).toBe("The network loses 10% and repeats 5% of messages for 40 ms.");
    expect(say({ type: "clock", node: 2, permille: 500 })).toBe("The clock of S3 runs at 0.5x speed for 40 ms.");
  });
});
