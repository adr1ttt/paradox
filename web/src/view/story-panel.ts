import { el } from "../dom";
import { count, seconds } from "../format";
import type { Player } from "../player";
import { eventCount, RULES, type StoryLine, tellStory } from "../story";
import type { Time } from "../types";

/** With more events than this the story explains nothing, so shrinking comes first. */
const TELLABLE = 14;

interface Handlers {
  onSeek(t: Time): void;
  onShrink(): void;
}

/** The failure on screen in plain words, with a way to jump to each moment. */
export class StoryPanel {
  readonly element = el("section", { class: "story" });
  private lines: { at: Time; row: HTMLElement }[] = [];
  private current: HTMLElement | null = null;

  constructor(private readonly player: Player, private readonly handlers: Handlers) {}

  refresh(): void {
    const { violation, scenario, timeline } = this.player;
    this.lines = [];
    if (!violation) {
      this.element.replaceChildren(
        el("h2", {}, "Nothing is broken"),
        el("p", {}, "Click a server or a link to break something, or drag across the cluster to split it. Then see if the servers recover."),
      );
      return;
    }
    const events = eventCount(scenario);
    const heading = el("h2", { class: "alarm" }, RULES[violation.rule]);
    const message = el("p", {}, violation.message);
    if (events > TELLABLE) {
      this.element.replaceChildren(
        heading,
        message,
        el("p", {}, `${count(events, "event")} led here, and most of them don't matter.`),
        el("button", { type: "button", onclick: this.handlers.onShrink }, "Find the ones that do"),
      );
      return;
    }
    this.element.replaceChildren(heading, message, el("ol", {}, ...tellStory(timeline).map((line) => this.row(line))));
  }

  /** Marks the last thing that happened before `t`. */
  follow(t: Time): void {
    const row = this.lines.findLast((line) => line.at <= t)?.row ?? null;
    if (row === this.current) return;
    this.current?.removeAttribute("aria-current");
    row?.setAttribute("aria-current", "step");
    this.current = row;
  }

  private row({ at, kind, text }: StoryLine): HTMLElement {
    const row = el(
      "button",
      { type: "button", class: kind, onclick: () => this.handlers.onSeek(at) },
      el("time", {}, seconds(at)),
      el("span", {}, text),
    );
    this.lines.push({ at, row });
    return el("li", {}, row);
  }
}
