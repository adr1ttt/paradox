import { MS } from "../format";
import type { Time } from "../types";

const NARROWEST: Time = 8 * MS;
const FOCUS: Time = 1_200 * MS;

/** The stretch of time that the diagram shows. */
export class Viewport {
  from: Time = 0;
  to: Time = 1;
  private end: Time = 1;

  get span(): Time {
    return this.to - this.from;
  }

  fit(end: Time): void {
    this.end = end;
    this.set(0, end);
  }

  /** Shows the last moments before `t`, or the whole run if it is short. */
  focus(t: Time, end: Time): void {
    this.fit(end);
    if (end > FOCUS) this.set(t - FOCUS * 0.95, FOCUS);
  }

  /** Keeps the current stretch when the run got longer or shorter. */
  resize(end: Time): void {
    this.end = end;
    this.set(this.from, this.span);
  }

  /** `factor` below 1 zooms in. `around` stays where it is on screen. */
  zoom(factor: number, around: Time): void {
    const span = Math.min(Math.max(this.span * factor, NARROWEST), this.end);
    const share = (around - this.from) / this.span;
    this.set(around - share * span, span);
  }

  pan(by: Time): void {
    this.set(this.from + by, this.span);
  }

  /** Scrolls so that `t` is visible, with room for what comes next. */
  follow(t: Time): void {
    const right = this.from + this.span * 0.94;
    if (t > right) this.pan(t - right);
    else if (t < this.from) this.set(t - this.span * 0.1, this.span);
  }

  private set(from: Time, span: Time): void {
    const width = Math.min(span, this.end);
    this.from = Math.min(Math.max(from, 0), this.end - width);
    this.to = this.from + width;
  }
}
