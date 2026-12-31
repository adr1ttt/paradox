import type { Actions } from "../actions";
import { el, setAttributes, setText, svg } from "../dom";
import { clientName, listValue, keyName, shortAction } from "../format";
import { activeFaults, isBlocked } from "../network";
import type { Player } from "../player";
import type { FaultKind, Flight, NodeId, OpRecord, Scenario } from "../types";
import { reachOf } from "./diagram";
import { Menu } from "./menu";
import { layRing, type Point, type Ring, splitByLine } from "./ring";
import { describeCluster, ServerCard } from "./server-card";
import { termVariable } from "./theme";

const SHORTEST_CUT = 40;
/** Half the width of the gap in a cut link, and half the length of its bars. */
const GAP = 7;
const BAR = 8;

type LinkState = "open" | "cutForward" | "cutBack" | "cut";

/** The cluster as it is at one moment, with messages on their way. */
export class Stage {
  private readonly picture = svg("svg", { "aria-hidden": "true" });
  private readonly links = svg("g");
  private readonly messages = svg("g");
  private readonly cutLine = svg("line", { class: "cut-line", visibility: "hidden" });
  private readonly caption = el("p", { class: "caption" });
  private readonly menu: Menu;
  private cards: ServerCard[] = [];
  private clients: HTMLElement[] = [];
  private wires: { a: NodeId; b: NodeId; wire: SVGPathElement; shapes: Record<LinkState, string> }[] = [];
  private ring: Ring = layRing(0, 0, 1, 0);

  constructor(
    private readonly root: HTMLElement,
    private readonly player: Player,
    private readonly actions: Actions,
  ) {
    this.picture.append(this.links, this.messages, this.cutLine);
    root.append(this.picture, this.caption);
    this.menu = new Menu(root);
    this.attachCutting();
  }

  /** Whether the machines on screen are the ones in `scenario`. */
  fits({ nodes, clients }: Scenario): boolean {
    return this.cards.length === nodes && this.clients.length === clients;
  }

  /** Rebuilds the machines for the current scenario and the current size. */
  layout(): void {
    const { nodes, clients } = this.player.scenario;
    const { clientWidth: width, clientHeight: height } = this.root;
    this.ring = layRing(width, height, nodes, clients);
    setAttributes(this.picture, { width, height });

    if (this.cards.length !== nodes) {
      for (const card of this.cards) card.element.remove();
      this.cards = Array.from({ length: nodes }, (_, node) => new ServerCard(node, (card) => this.openServer(card)));
      this.root.append(...this.cards.map((card) => card.element));
    }
    this.cards.forEach((card, node) => card.place(this.ring.servers[node], this.ring.box.width, this.ring.box.height));

    for (const client of this.clients) client.remove();
    this.clients = this.ring.clients.map(({ x, y }, i) =>
      el("div", { class: "client", style: `transform: translate(${x}px, ${y}px) translate(-50%, -50%)` }, el("b", {}, clientName(i)), el("span")),
    );
    this.root.append(...this.clients);
    this.layLinks(nodes);
  }

  draw(): void {
    const { player } = this;
    const { scenario, timeline, t } = player;
    const violation = player.violation && t >= player.violation.at ? player.violation : null;
    const frames = this.cards.map((card) => timeline.frameAt(card.node, t));
    frames.forEach((frame, node) => this.cards[node].show(frame, violation?.nodes.includes(node) ?? false));
    this.clients.forEach((client, i) => setText(client.lastElementChild!, describeClient(timeline.clientAt(i, t), t)));
    setText(this.caption, violation ? violation.message : describeCluster(frames));
    this.caption.classList.toggle("broken", violation !== null);
    this.drawLinks(activeFaults(scenario, t), scenario.nodes);
    this.drawMessages([...timeline.flightsBetween(t, t)]);
  }

  private openServer(card: ServerCard): void {
    const { x, y } = this.ring.servers[card.node];
    this.menu.toggle(card.element, { x, y: y + this.ring.box.height / 2 + 4 }, this.actions.forServer(card.node));
  }

  private layLinks(nodes: number): void {
    this.wires = [];
    this.links.replaceChildren();
    for (let a = 0; a < nodes; a++) {
      for (let b = a + 1; b < nodes; b++) {
        const [from, to] = [this.ring.servers[a], this.ring.servers[b]];
        const ends = { x1: from.x, y1: from.y, x2: to.x, y2: to.y };
        const wire = svg("path", { class: "link" });
        const target = svg("line", { ...ends, class: "link-target" });
        const group = svg("g");
        const middle = { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 + 8 };
        target.addEventListener("click", () =>
          this.menu.toggle(target as unknown as HTMLElement, middle, this.actions.forLink(a, b)),
        );
        group.append(wire, target);
        this.links.append(group);
        this.wires.push({ a, b, wire, shapes: linkShapes(from, to) });
      }
    }
  }

  private drawLinks(faults: FaultKind[], servers: number): void {
    for (const { a, b, wire, shapes } of this.wires) {
      const forward = isBlocked(faults, a, b, servers);
      const back = isBlocked(faults, b, a, servers);
      const state = forward && back ? "cut" : forward ? "cutForward" : back ? "cutBack" : "open";
      const slow = faults.some((kind) => kind.type === "slow" && [a, b].includes(kind.from) && [a, b].includes(kind.to));
      setAttributes(wire, { d: shapes[state] });
      wire.classList.toggle("broken", state !== "open");
      wire.classList.toggle("slow", slow);
    }
  }

  private drawMessages(flights: Flight[]): void {
    while (this.messages.childElementCount > flights.length) this.messages.lastElementChild!.remove();
    while (this.messages.childElementCount < flights.length) this.messages.append(svg("path"));
    flights.forEach((flight, i) => this.drawMessage(this.messages.children[i], flight));
  }

  private drawMessage(shape: Element, flight: Flight): void {
    const progress = (this.player.t - flight.sent) / Math.max(1, flight.arrives - flight.sent);
    const reach = reachOf(flight);
    const [from, to] = [this.pointOf(flight.from), this.pointOf(flight.to)];
    const along = Math.min(progress, reach);
    const x = from.x + (to.x - from.x) * along;
    const y = from.y + (to.y - from.y) * along;
    const stopped = progress > reach;
    setAttributes(shape, {
      d: stopped ? "M-4-4L4 4M-4 4L4-4" : outline(flight),
      class: `message ${stopped ? "stopped" : fill(flight)}`,
      transform: `translate(${x} ${y})`,
      style: `--term: ${termVariable(flight.term)}`,
    });
  }

  private pointOf(node: NodeId): Point {
    const { servers, clients } = this.ring;
    return node < servers.length ? servers[node] : clients[node - servers.length];
  }

  /** Dragging a line across the empty stage splits the servers it separates. */
  private attachCutting(): void {
    let start: Point | null = null;
    const place = (event: PointerEvent): Point => {
      const box = this.root.getBoundingClientRect();
      return { x: event.clientX - box.left, y: event.clientY - box.top };
    };
    const isFarFrom = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y) > SHORTEST_CUT;
    this.picture.addEventListener("pointerdown", (event) => {
      if (event.button === 0) start = place(event);
    });
    this.picture.addEventListener("pointermove", (event) => {
      if (!start) return;
      const end = place(event);
      if (!isFarFrom(start, end)) return;
      this.picture.setPointerCapture(event.pointerId);
      setAttributes(this.cutLine, { x1: start.x, y1: start.y, x2: end.x, y2: end.y, visibility: "visible" });
    });
    this.picture.addEventListener("pointerup", (event) => {
      const end = place(event);
      if (start && isFarFrom(start, end)) {
        const side = splitByLine(this.ring.servers, start, end);
        if (side.length > 0) this.actions.split(side);
      }
      start = null;
      this.cutLine.setAttribute("visibility", "hidden");
    });
    this.picture.addEventListener("pointercancel", () => {
      start = null;
      this.cutLine.setAttribute("visibility", "hidden");
    });
  }
}

/**
 * A cut link has a gap, with a bar on each side from which messages can't cross.
 */
function linkShapes(a: Point, b: Point): Record<LinkState, string> {
  const length = Math.hypot(b.x - a.x, b.y - a.y) || 1;
  const [ux, uy] = [(b.x - a.x) / length, (b.y - a.y) / length];
  const middle = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
  const near = { x: middle.x - ux * GAP, y: middle.y - uy * GAP };
  const far = { x: middle.x + ux * GAP, y: middle.y + uy * GAP };
  const bar = ({ x, y }: Point) => `M${x - uy * BAR} ${y + ux * BAR}L${x + uy * BAR} ${y - ux * BAR}`;
  const stubs = `M${a.x} ${a.y}L${near.x} ${near.y}M${far.x} ${far.y}L${b.x} ${b.y}`;
  return {
    open: `M${a.x} ${a.y}L${b.x} ${b.y}`,
    cutForward: stubs + bar(near),
    cutBack: stubs + bar(far),
    cut: stubs + bar(near) + bar(far),
  };
}

/** Votes are diamonds, data and client messages squares, the rest dots. */
function outline({ kind }: Flight): string {
  switch (kind) {
    case "voteRequest":
    case "voteReply":
      return "M0-7L7 0L0 7L-7 0Z";
    case "append":
    case "snapshot":
    case "clientRequest":
    case "clientReply":
      return "M-5-5H5V5H-5Z";
    default:
      return "M-3.5 0A3.5 3.5 0 1 1 3.5 0A3.5 3.5 0 1 1-3.5 0Z";
  }
}

function fill({ kind }: Flight): string {
  return kind.endsWith("Reply") ? "reply" : "request";
}

function describeClient(request: OpRecord | null, t: number): string {
  if (!request) return "idle";
  const { key, action, returned, value } = request;
  if (returned === null || returned > t) return `${shortAction(key, action)} …`;
  return action.type === "get" ? `${keyName(key)} is ${listValue(value.slice(-3))}` : `${shortAction(key, action)} done`;
}
