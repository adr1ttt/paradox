import { el, setText } from "../dom";
import { seconds } from "../format";
import type { Player } from "../player";
import type { Diagram } from "./diagram";

const SPEEDS = [0.01, 0.03, 0.1, 0.3, 1];

/** Playback controls between the stage and the diagram. */
export class Transport {
  readonly element: HTMLElement;
  private readonly play = el("button", { type: "button", class: "play" });
  private readonly clock = el("output", { class: "clock", "aria-label": "Time in the run" });
  private readonly failure = el("button", { type: "button", class: "failure" }, "Go to the failure");

  constructor(private readonly player: Player, diagram: Diagram) {
    this.play.onclick = () => player.toggle();
    this.failure.onclick = () => this.goToFailure();
    const speed = el(
      "select",
      { "aria-label": "Playback speed", onchange: () => (player.speed = Number(speed.value)) },
      ...SPEEDS.map((value) => el("option", { value, selected: value === player.speed }, `${value}x speed`)),
    );
    const zoom = (factor: number) => () => diagram.view.zoom(factor, player.t);
    this.element = el(
      "div",
      { class: "transport" },
      this.play,
      el("button", { type: "button", "aria-label": "Previous event", title: "Previous event", onclick: () => this.step(-1) }, "‹"),
      el("button", { type: "button", "aria-label": "Next event", title: "Next event", onclick: () => this.step(1) }, "›"),
      this.clock,
      speed,
      this.failure,
      el(
        "span",
        { class: "zoom" },
        el("button", { type: "button", "aria-label": "Zoom out", title: "Zoom out", onclick: zoom(2) }, "−"),
        el("button", { type: "button", "aria-label": "Zoom in", title: "Zoom in", onclick: zoom(0.5) }, "+"),
        el("button", { type: "button", onclick: () => diagram.view.fit(player.scenario.duration) }, "Show all"),
      ),
    );
  }

  draw(): void {
    setText(this.play, this.player.playing ? "Pause" : "Play");
    setText(this.clock, seconds(this.player.t, 4));
    this.failure.disabled = !this.player.violation;
  }

  step(direction: 1 | -1): void {
    const { player } = this;
    player.playing = false;
    const next = direction > 0 ? player.timeline.momentAfter(player.t) : player.timeline.momentBefore(player.t);
    if (next !== null) player.seek(next);
  }

  private goToFailure(): void {
    this.player.playing = false;
    if (this.player.violation) this.player.seek(this.player.violation.at);
  }
}
