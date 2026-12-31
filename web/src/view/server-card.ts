import { el, setText } from "../dom";
import { keyName, listed, serverName, shortAction } from "../format";
import type { LogCell, NodeFrame, NodeId } from "../types";
import type { Point } from "./ring";
import { termVariable } from "./theme";

const CELL = 13;
/** Room for the snapshot label, which appears once the log is compacted. */
const SNAPSHOT = 42;

/** One server on the stage: its role, term, log and data. */
export class ServerCard {
  readonly element: HTMLButtonElement;
  private readonly role = el("span", { class: "role" });
  private readonly termNumber = el("span");
  private readonly term = el("span", { class: "term" }, el("span", { class: "word" }, "term "), this.termNumber);
  /** Entries that a snapshot replaced, as in "1–12". */
  private readonly snapshot = el("span", { class: "snapshot" });
  private readonly log = el("span", { class: "log" });
  private readonly store = el("span", { class: "store" });
  private frame: NodeFrame | null = null;
  private cells = 0;

  constructor(readonly node: NodeId, onOpen: (card: ServerCard) => void) {
    this.element = el(
      "button",
      { class: "server", type: "button", "aria-haspopup": "menu", onclick: () => onOpen(this) },
      el("span", { class: "head" }, el("b", {}, serverName(node)), this.role, this.term),
      el("span", { class: "history" }, this.snapshot, this.log),
      this.store,
    );
  }

  place({ x, y }: Point, width: number, height: number): void {
    Object.assign(this.element.style, {
      width: `${width}px`,
      height: `${height}px`,
      transform: `translate(${x - width / 2}px, ${y - height / 2}px)`,
    });
    this.cells = Math.floor((width - 20 - SNAPSHOT) / CELL);
    this.frame = null;
  }

  show(frame: NodeFrame, broken: boolean): void {
    this.element.classList.toggle("broken", broken);
    if (frame === this.frame) return;
    this.frame = frame;
    const down = frame.status === "down";
    this.element.dataset.role = down ? "down" : frame.role;
    this.element.dataset.status = frame.status;
    this.element.style.setProperty("--term", termVariable(frame.term));
    setText(this.role, { up: frame.role, paused: "frozen", down: "down" }[frame.status]);
    this.term.hidden = down;
    setText(this.termNumber, String(frame.term));
    setText(this.snapshot, down || frame.snapshot === 0 ? "" : `1–${frame.snapshot}`);
    this.snapshot.title = `Entries 1 to ${frame.snapshot} were folded into a snapshot`;
    this.showLog(down ? [] : frame.log, frame.commit);
    setText(this.store, down ? "memory lost" : describeStore(frame));
  }

  private showLog(log: LogCell[], commit: number): void {
    const visible = log.slice(-this.cells);
    while (this.log.childElementCount > visible.length) this.log.lastElementChild!.remove();
    while (this.log.childElementCount < visible.length) this.log.append(el("i"));
    visible.forEach((cell, i) => {
      const box = this.log.children[i] as HTMLElement;
      box.style.setProperty("--term", termVariable(cell.term));
      box.className = cell.index <= commit ? "committed" : "";
      box.title = describeCell(cell, commit);
    });
  }
}

function describeCell(cell: LogCell, commit: number): string {
  const what = cell.action && cell.key !== null ? shortAction(cell.key, cell.action) : "start of a leader's term";
  return `Entry ${cell.index}, term ${cell.term}: ${what}${cell.index <= commit ? "" : " (not confirmed yet)"}`;
}

function describeStore(frame: NodeFrame): string {
  if (frame.store.length === 0) return "no data yet";
  return frame.store.map(({ key, value }) => `${keyName(key)} ${value.slice(-3).join(" ")}`).join("   ");
}

/** "S2 leads term 3.", or what stands in the way of that. */
export function describeCluster(frames: NodeFrame[]): string {
  const leaders = frames.filter((frame) => frame.role === "leader" && frame.status !== "down");
  if (leaders.length === 0) return "No leader right now.";
  if (leaders.length === 1) return `${serverName(leaders[0].node)} leads term ${leaders[0].term}.`;
  return `${listed(leaders.map((frame) => serverName(frame.node)))} each think they lead.`;
}
