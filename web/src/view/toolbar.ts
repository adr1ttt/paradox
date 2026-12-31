import type { Actions } from "../actions";
import { el } from "../dom";

/** The most telling things to do, for people who haven't found the servers yet. */
export class Toolbar {
  readonly element: HTMLElement;
  private readonly crash: HTMLButtonElement;
  private readonly isolate: HTMLButtonElement;
  private readonly heal: HTMLButtonElement;

  constructor(private readonly actions: Actions, onRestart: () => void) {
    const button = (label: string, onclick: () => void) => el("button", { type: "button", onclick }, label);
    const onLeader = (action: (node: number) => void) => () => {
      const leader = actions.leader();
      if (leader !== null) action(leader);
    };
    this.crash = button("Crash the leader", onLeader(actions.crash));
    this.isolate = button("Cut the leader off", onLeader(actions.isolate));
    this.heal = button("Repair everything", actions.healAll);
    this.element = el(
      "div",
      { class: "toolbar" },
      this.crash,
      this.isolate,
      button("Write data", () => actions.write()),
      this.heal,
      button("Start a new cluster", onRestart),
    );
  }

  draw(): void {
    const noLeader = this.actions.leader() === null;
    this.crash.disabled = noLeader;
    this.isolate.disabled = noLeader;
    this.heal.disabled = !this.actions.hasFaults();
  }
}
