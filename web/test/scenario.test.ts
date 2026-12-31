import { describe, expect, it } from "vitest";
import { MS } from "../src/format";
import { addFaults, addOp, branch, extend, freshScenario, heal, isActive, nextValue, UNTIL_HEALED } from "../src/scenario";
import type { FaultKind } from "../src/types";

const T = 1_000 * MS;
const crash: FaultKind = { type: "crash", node: 1 };

describe("editing a scenario", () => {
  const fresh = freshScenario(1, null);

  it("keeps the past and drops the planned future when branching", () => {
    const planned = { ...fresh, faults: [{ at: 2 * T, until: 3 * T, kind: crash }] };
    const branched = branch(planned, T);
    expect(branched.faults).toEqual([]);
    expect(branched.ops).toEqual(fresh.ops.filter((op) => op.at <= T));
  });

  it("starts a fault just after now and ends it when healed", () => {
    const broken = addFaults(fresh, T, [crash]);
    expect(broken.faults[0]).toMatchObject({ at: T + 1, until: UNTIL_HEALED });
    const healed = heal(broken, 2 * T, (kind) => kind.type === "crash");
    expect(healed.faults[0].until).toBe(2 * T + 1);
    expect(isActive(healed.faults[0], 2 * T)).toBe(true);
    expect(isActive(healed.faults[0], 2 * T + 1)).toBe(false);
  });

  it("heals only the faults that match and are still active", () => {
    const broken = addFaults(addFaults(fresh, T, [crash]), T, [{ type: "pause", node: 2 }]);
    const healed = heal(broken, 2 * T, (kind) => kind.type === "pause");
    expect(healed.faults.map((fault) => fault.until)).toEqual([UNTIL_HEALED, 2 * T + 1]);
  });

  it("extends a run without touching what is there or adding to the past", () => {
    const sparse = { ...fresh, ops: fresh.ops.slice(0, 1) };
    const longer = extend(sparse, 2 * T, 4 * T);
    expect(longer.ops[0]).toEqual(sparse.ops[0]);
    expect(longer.ops.slice(1).every((op) => op.at > 2 * T && op.at < 4 * T)).toBe(true);
    expect(longer.ops.length).toBeGreaterThan(5);
  });

  it("works with whole microseconds, whatever moment is on screen", () => {
    const t = T + 0.4;
    const edited = heal(addFaults(branch(fresh, t), t, [crash]), t + 5, () => true);
    const times = [...edited.faults.flatMap((fault) => [fault.at, fault.until]), ...extend(edited, t, 3 * T).ops.map((op) => op.at)];
    expect(times.every(Number.isInteger)).toBe(true);
  });

  it("never reuses a value", () => {
    const written = addOp(fresh, T, 0, 0, { type: "append", value: nextValue(fresh) });
    const values = extend(written, 3 * T, 5 * T).ops.flatMap(({ action }) => ("value" in action ? [action.value] : []));
    expect(new Set(values).size).toBe(values.length);
  });
});
