import { MS, SECOND } from "./format";
import { branch, extend } from "./scenario";
import { Timeline } from "./timeline";
import type { Engine, Scenario, Time, Violation } from "./types";

const LOOKAHEAD = SECOND / 2;
const CHUNK = 2 * SECOND;
/** Recordings grow with the run, so a live cluster stops here. */
const LONGEST_LIVE_RUN = 30 * SECOND;
/** Playback slows down in this window before the failure. */
const SLOW_WINDOW = 40 * MS;

/** A scenario, its recording, and the moment that is on screen. */
export class Player {
  timeline!: Timeline;
  t: Time = 0;
  playing = false;
  /** Virtual seconds per real second. */
  speed = 0.1;
  /** A live run has no end yet, and what lies after `horizon` stays hidden. */
  live = false;
  horizon: Time = 0;

  private readonly listeners: (() => void)[] = [];

  constructor(private readonly engine: Engine) {}

  get scenario(): Scenario {
    return this.timeline.recording.scenario;
  }

  /** The broken rule, unless it lies in the hidden future of a live run. */
  get violation(): Violation | null {
    const { violation } = this.timeline.recording;
    return violation && violation.at <= this.horizon ? violation : null;
  }

  /** Calls `listener` when the recording is replaced, but not when time moves. */
  onRecording(listener: () => void): void {
    this.listeners.push(listener);
  }

  load(scenario: Scenario, { live = false, at = 0 } = {}): void {
    this.live = live;
    this.t = at;
    this.horizon = live ? at : scenario.duration;
    this.record(scenario);
  }

  /** Changes the run from now on. The rest of the old future is dropped. */
  edit(change: (scenario: Scenario, t: Time) => Scenario): void {
    const { t } = this;
    this.live = true;
    this.horizon = t;
    this.record(extend(change(branch(this.scenario, t), t), t, Math.ceil(t) + CHUNK));
    this.playing = true;
  }

  seek(t: Time): void {
    const end = this.live ? this.horizon : this.scenario.duration;
    this.t = Math.min(Math.max(t, 0), end);
  }

  toggle(): void {
    if (!this.playing && !this.live && this.t >= this.scenario.duration) this.t = 0;
    this.playing = !this.playing;
  }

  /** Moves playback on by `elapsed` real milliseconds. */
  tick(elapsed: number): void {
    if (!this.playing) return;
    const { violation } = this.timeline.recording;
    const near = violation && this.t < violation.at && violation.at - this.t < SLOW_WINDOW;
    let next = this.t + elapsed * MS * this.speed * (near ? 0.4 : 1);
    if (violation && this.t < violation.at && next >= violation.at) {
      next = violation.at;
      this.playing = false;
    }
    this.advanceTo(next);
  }

  private advanceTo(next: Time): void {
    const { duration } = this.scenario;
    const wasHidden = this.violation === null;
    if (next >= duration) this.playing = false;
    this.t = Math.min(next, duration);
    this.horizon = Math.max(this.horizon, this.t);
    if (this.live && this.t > duration - LOOKAHEAD && duration < LONGEST_LIVE_RUN) {
      this.record(extend(this.scenario, duration, duration + CHUNK));
    } else if (wasHidden && this.violation) {
      this.announce();
    }
  }

  private record(scenario: Scenario): void {
    this.timeline = new Timeline(this.engine.record(scenario));
    this.announce();
  }

  private announce(): void {
    for (const listener of this.listeners) listener();
  }
}
