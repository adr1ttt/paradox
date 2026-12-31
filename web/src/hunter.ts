import { eventCount } from "./story";
import type { BugId, Engine, Scenario } from "./types";

export type HuntState =
  | { phase: "idle" }
  | { phase: "hunting"; runs: number; elapsed: number }
  | { phase: "clean"; runs: number; elapsed: number }
  | { phase: "shrinking"; found: Scenario; current: Scenario; hunted: number; runs: number; changes: string[] }
  | { phase: "done"; found: Scenario; current: Scenario; hunted: number; runs: number; changes: string[] };

const SLICE_MS = 8;
/** A shrink step can return after one run, which says little about the next. */
const LARGEST_BATCH = 256;
const CLEAN_RUNS = 5_000;
/** Shrinking is over in a blink, so its steps are shown one at a time. */
const STEP_MS = 90;

/** Hunts and shrinks on the main thread in slices that leave time to draw. */
export class Hunter {
  state: HuntState = { phase: "idle" };
  private job = 0;

  constructor(
    private readonly engine: Engine,
    private readonly onChange: (state: HuntState) => void,
  ) {}

  stop(): void {
    this.job++;
    this.update({ phase: "idle" });
  }

  /** Resolves with the smallest failing scenario, or `null` if there is none. */
  async hunt(bug: BugId | null, firstSeed: number): Promise<Scenario | null> {
    const job = ++this.job;
    const started = performance.now();
    let runs = 0;
    let batch = 1;
    while (bug !== null || runs < CLEAN_RUNS) {
      const sliceStart = performance.now();
      const result = this.engine.hunt(bug, firstSeed + runs, batch);
      runs += result.runs;
      if (result.found) return this.shrinkFound(result.found, runs, job);
      this.update({ phase: "hunting", runs, elapsed: performance.now() - started });
      batch = resize(batch, performance.now() - sliceStart);
      await nextFrame();
      if (job !== this.job) return null;
    }
    this.update({ phase: "clean", runs, elapsed: performance.now() - started });
    return null;
  }

  shrink(scenario: Scenario): Promise<Scenario | null> {
    return this.shrinkFound(scenario, 0, ++this.job);
  }

  private async shrinkFound(found: Scenario, hunted: number, job: number): Promise<Scenario | null> {
    const shrinker = this.engine.shrinker(found);
    const changes: string[] = [];
    let runs = 0;
    let batch = 1;
    let nextStep = 0;
    this.update({ phase: "shrinking", found, current: found, hunted, runs, changes });
    try {
      while (!shrinker.done()) {
        await nextFrame();
        if (job !== this.job) return null;
        const sliceStart = performance.now();
        if (sliceStart < nextStep) continue;
        const step = shrinker.advance(batch);
        batch = resize(batch, performance.now() - sliceStart);
        if (!step) continue;
        changes.push(step.change);
        runs = step.runs;
        nextStep = sliceStart + STEP_MS;
        this.update({ phase: "shrinking", found, current: step.scenario, hunted, runs, changes });
      }
      const current = shrinker.best();
      this.update({ phase: "done", found, current, hunted, runs, changes });
      return current;
    } finally {
      shrinker.free();
    }
  }

  private update(state: HuntState): void {
    this.state = state;
    this.onChange(state);
  }
}

export function eventsLeft(state: HuntState): number {
  return "current" in state ? eventCount(state.current) : 0;
}

/** Aims the next batch at one time slice. */
function resize(batch: number, took: number): number {
  const factor = Math.min(2, Math.max(0.25, SLICE_MS / Math.max(took, 0.1)));
  return Math.min(LARGEST_BATCH, Math.max(1, Math.round(batch * factor)));
}

const nextFrame = () => new Promise((resolve) => requestAnimationFrame(resolve));
