import { el, setText } from "../dom";
import { count } from "../format";
import { eventsLeft, type HuntState } from "../hunter";
import { eventCount } from "../story";
import type { BugId, BugInfo, Scenario } from "../types";

interface Handlers {
  onPick(bug: BugId | null): void;
  onHunt(): void;
  onStop(): void;
}

/** Choosing a planted mistake, and watching the search for it. */
export class HuntPanel {
  readonly element: HTMLElement;
  private readonly picker: HTMLSelectElement;
  private readonly about = el("p", { class: "about" });
  private readonly button = el("button", { type: "button", class: "primary" });
  private readonly progress = el("p", { class: "progress", role: "status" });
  private readonly marks = el("div", { class: "marks", "aria-hidden": "true" });
  private readonly change = el("p", { class: "change" });
  private running = false;

  constructor(private readonly bugs: BugInfo[], handlers: Handlers) {
    this.picker = el(
      "select",
      { id: "bug", onchange: () => handlers.onPick(this.picked) },
      el("option", { value: "" }, "No mistake: correct Raft"),
      ...bugs.map((bug) => el("option", { value: bug.id }, bug.title)),
    );
    this.button.onclick = () => (this.running ? handlers.onStop() : handlers.onHunt());
    this.element = el(
      "section",
      {},
      el("h2", {}, el("label", { for: "bug" }, "Planted mistake")),
      this.picker,
      this.about,
      this.button,
      el("div", { class: "hunt" }, this.progress, this.marks, this.change),
    );
    this.show({ phase: "idle" });
  }

  get picked(): BugId | null {
    return (this.picker.value || null) as BugId | null;
  }

  pick(bug: BugId | null): void {
    this.picker.value = bug ?? "";
    const info = this.bugs.find(({ id }) => id === bug);
    setText(
      this.about,
      info
        ? `${info.mistake} ${info.consequence}`
        : "The servers follow the Raft algorithm as written. A hunt should come back empty.",
    );
  }

  show(state: HuntState): void {
    this.running = state.phase === "hunting" || state.phase === "shrinking";
    setText(this.button, this.running ? "Stop" : "Hunt for a failure");
    setText(this.progress, describeProgress(state));
    setText(this.change, state.phase === "shrinking" ? (state.changes.at(-1) ?? "Looking for the events that matter.") : "");
    this.showMarks("current" in state ? state : null);
  }

  /** One mark per event. Those that turned out not to matter fade. */
  private showMarks(state: { found: Scenario; current: Scenario } | null): void {
    const total = state ? eventCount(state.found) : 0;
    const left = state ? eventCount(state.current) : 0;
    while (this.marks.childElementCount > total) this.marks.lastElementChild!.remove();
    while (this.marks.childElementCount < total) this.marks.append(el("i"));
    [...this.marks.children].forEach((mark, i) => {
      const kept = i < left;
      mark.className = kept ? (i < state!.current.faults.length ? "fault" : "op") : "";
    });
  }
}

function describeProgress(state: HuntState): string {
  switch (state.phase) {
    case "idle":
      return "Each run is a new cluster with random crashes, network cuts and delays.";
    case "hunting":
      return `${count(state.runs, "run")}, nothing broken yet. ${speed(state)}`;
    case "clean":
      return `${count(state.runs, "run")} and nothing broke. ${speed(state)}`;
    case "shrinking":
      return `${broke(state.hunted)}Shrinking: ${eventsLeft(state)} of ${count(eventCount(state.found), "event")} left.`;
    case "done":
      return `${broke(state.hunted)}Cut from ${count(eventCount(state.found), "event")} to ${eventsLeft(state)} in ${count(state.runs, "more run")}.`;
  }
}

const broke = (hunted: number) => (hunted > 0 ? `Run ${hunted.toLocaleString("en")} broke. ` : "");

function speed({ runs, elapsed }: { runs: number; elapsed: number }): string {
  return elapsed < 200 ? "" : `${count(Math.round((runs / elapsed) * 1000), "run")} per second.`;
}
