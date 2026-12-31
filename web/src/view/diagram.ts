import { clientName, MS, seconds, serverName, shortAction } from "../format";
import type { Player } from "../player";
import type { Fault, Flight, NodeFrame, OpRecord, Time } from "../types";
import { AXIS, faultLanes, type Lanes, layLanes, OVERVIEW } from "./lanes";
import { type Theme, termColour } from "./theme";
import { Viewport } from "./viewport";

const GUTTER = 40;
/** Keeps a failure at the very end of a run clear of the edge. */
const MARGIN = 14;
const BAND = { follower: 2, candidate: 5, leader: 11 };
const TICKS = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000].map((ms) => ms * MS);

/**
 * The space-time diagram: one lane per machine, time to the right, and a
 * slanted line for each message. It is also the scrubber.
 */
export class Diagram {
  readonly view = new Viewport();
  private readonly context: CanvasRenderingContext2D;
  private lanes: Lanes = layLanes(1, 0, false);
  private width = 0;
  private drawn = "";

  constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly player: Player,
    private theme: Theme,
  ) {
    this.context = canvas.getContext("2d")!;
  }

  /** Forces the next `draw` to paint everything again. */
  invalidate(theme = this.theme): void {
    this.theme = theme;
    this.drawn = "";
  }

  resize(width: number): void {
    const { nodes, clients } = this.player.scenario;
    this.width = width;
    this.lanes = layLanes(nodes, clients, width < 600);
    const scale = window.devicePixelRatio || 1;
    this.canvas.width = Math.round(width * scale);
    this.canvas.height = Math.round(this.lanes.height * scale);
    this.canvas.style.height = `${this.lanes.height}px`;
    this.context.setTransform(scale, 0, 0, scale, 0, 0);
    this.invalidate();
  }

  xOf(t: Time): number {
    return GUTTER + ((t - this.view.from) / this.view.span) * this.plotWidth;
  }

  timeAt(x: number): Time {
    return this.view.from + ((x - GUTTER) / this.plotWidth) * this.view.span;
  }

  overviewTimeAt(x: number): Time {
    return ((x - GUTTER) / this.plotWidth) * this.player.scenario.duration;
  }

  isOverview(y: number): boolean {
    return y > this.lanes.height - OVERVIEW;
  }

  /** Paints the diagram, unless it would look the same as last time. */
  draw(): void {
    const { player, view } = this;
    const hiddenEdge = player.live ? player.horizon : 0;
    const state = `${view.from}|${view.to}|${hiddenEdge}|${player.t}|${player.violation?.at}`;
    if (state === this.drawn) return;
    this.drawn = state;

    const { context: c, width, lanes } = this;
    c.clearRect(0, 0, width, lanes.height);
    this.drawAxis();
    this.drawLabels();
    c.save();
    c.beginPath();
    c.rect(GUTTER, 0, width - GUTTER, lanes.height - OVERVIEW);
    c.clip();
    this.drawRules();
    this.drawFlights();
    for (let node = 0; node < lanes.servers; node++) this.drawServer(node);
    this.drawFaults();
    this.drawRequests();
    this.drawViolation();
    this.dimFuture();
    this.drawPlayhead();
    c.restore();
    this.drawOverview();
  }

  private get plotWidth(): number {
    return Math.max(1, this.width - GUTTER - MARGIN);
  }

  /** Nothing to the right of this is known yet. */
  private get edge(): Time {
    return this.player.live ? this.player.horizon : this.player.scenario.duration;
  }

  private drawAxis(): void {
    const { context: c, theme, view } = this;
    const spacing = TICKS.find((tick) => (tick / view.span) * this.plotWidth >= 74) ?? TICKS[TICKS.length - 1];
    const digits = spacing >= 1000 * MS ? 0 : spacing >= 100 * MS ? 1 : spacing >= 10 * MS ? 2 : 3;
    c.font = `11px ${theme.mono}`;
    c.textBaseline = "middle";
    c.textAlign = "left";
    for (let t = Math.ceil(view.from / spacing) * spacing; t <= view.to; t += spacing) {
      const x = Math.round(this.xOf(t)) + 0.5;
      c.strokeStyle = theme.line;
      c.lineWidth = 1;
      this.line(x, 4, x, this.lanes.height - OVERVIEW);
      if (x > this.width - 50) continue;
      c.fillStyle = theme.soft;
      c.fillText(seconds(t, digits), x + 5, 10);
    }
  }

  private drawLabels(): void {
    const { context: c, theme, lanes } = this;
    c.textAlign = "left";
    c.fillStyle = theme.ink;
    c.font = `600 13px ${theme.text}`;
    for (let node = 0; node < lanes.servers; node++) c.fillText(serverName(node), 4, lanes.centre(node) + 1);
    c.fillStyle = theme.soft;
    c.font = `12px ${theme.text}`;
    for (let i = 0; i < lanes.clients; i++) c.fillText(clientName(i), 4, lanes.centre(lanes.servers + i) + 1);
  }

  private drawRules(): void {
    const { context: c, theme, lanes } = this;
    c.strokeStyle = theme.line;
    c.lineWidth = 1;
    for (let node = 0; node < lanes.servers + lanes.clients; node++) {
      const y = Math.round(lanes.centre(node)) + 0.5;
      this.line(GUTTER, y, this.width, y);
    }
  }

  private drawFlights(): void {
    const { context: c, view, theme } = this;
    const pixelsPerMs = (this.plotWidth / view.span) * MS;
    const density = Math.min(1, 0.3 + pixelsPerMs / 4);
    const batches = new Map<string, Flight[]>();
    for (const flight of this.player.timeline.flightsBetween(view.from, Math.min(view.to, this.edge))) {
      const style = `${flight.term}|${isQuiet(flight) ? 0.28 : 0.8}`;
      const batch = batches.get(style);
      if (batch) batch.push(flight);
      else batches.set(style, [flight]);
    }
    for (const [style, flights] of batches) {
      const [term, strength] = style.split("|").map(Number);
      c.strokeStyle = termColour(theme, term);
      c.globalAlpha = strength * density;
      c.lineWidth = strength > 0.5 ? 1.4 : 1;
      c.beginPath();
      for (const flight of flights) this.traceFlight(flight, pixelsPerMs > 1);
      c.stroke();
    }
    c.globalAlpha = 1;
  }

  private traceFlight(flight: Flight, detailed: boolean): void {
    const { context: c, lanes } = this;
    const reach = reachOf(flight);
    const [x0, y0] = [this.xOf(flight.sent), lanes.centre(flight.from)];
    const x1 = x0 + (this.xOf(flight.arrives) - x0) * reach;
    const y1 = y0 + (lanes.centre(flight.to) - y0) * reach;
    c.moveTo(x0, y0);
    c.lineTo(x1, y1);
    if (detailed && reach < 1) {
      c.moveTo(x1 - 3, y1 - 3);
      c.lineTo(x1 + 3, y1 + 3);
      c.moveTo(x1 - 3, y1 + 3);
      c.lineTo(x1 + 3, y1 - 3);
    }
  }

  private drawServer(node: number): void {
    const { timeline } = this.player;
    const { from, to } = this.view;
    const last = Math.min(to, this.edge);
    if (last <= from) return;
    const frames = timeline.framesOf(node);
    let i = frames.indexOf(timeline.frameAt(node, from));
    let start = from;
    for (; i < frames.length && frames[i].at <= last; i++) {
      const next = frames[i + 1];
      const end = Math.min(next?.at ?? last, last);
      if (!next || end === last || !looksSame(frames[i], next)) {
        this.drawBand(node, frames[i], start, end);
        start = end;
      }
      if (next && next.at <= last && next.commit > frames[i].commit) this.drawCommit(node, next.at);
    }
  }

  private drawBand(node: number, frame: NodeFrame, from: Time, to: Time): void {
    if (frame.status === "down") return;
    const { context: c, theme } = this;
    const y = this.lanes.centre(node);
    const thickness = BAND[frame.role];
    const x = this.xOf(from);
    const width = Math.max(1, this.xOf(to) - x);
    c.fillStyle = termColour(theme, frame.term);
    if (frame.role === "candidate") {
      c.fillStyle = theme.paper;
      c.fillRect(x, y - thickness / 2, width, thickness);
      c.strokeStyle = termColour(theme, frame.term);
      c.lineWidth = 1.5;
      c.strokeRect(x, y - thickness / 2, width, thickness);
    } else {
      c.fillRect(x, y - thickness / 2, width, thickness);
    }
    if (frame.role === "leader" && width > 64) {
      c.font = `600 11px ${theme.text}`;
      const label = `Term ${frame.term}`;
      const labelX = Math.max(x, GUTTER) + 6;
      c.fillText(label, labelX, y - 13);
    }
  }

  /** A notch where the server learned that more entries are safe. */
  private drawCommit(node: number, at: Time): void {
    const { context: c, theme } = this;
    const y = this.lanes.centre(node);
    c.fillStyle = theme.ink;
    c.fillRect(this.xOf(at) - 0.75, y + 2, 1.5, 7);
  }

  private drawFaults(): void {
    for (const fault of this.player.scenario.faults) {
      if (fault.at > Math.min(this.view.to, this.edge) || fault.until < this.view.from) continue;
      const { nodes, label } = faultLanes(fault.kind, this.lanes.servers);
      const half = this.lanes.serverHeight / 2 - 5;
      for (const node of nodes) {
        const y = this.lanes.centre(node);
        this.drawFault(fault, y - half, half * 2, label);
      }
      if (nodes.length === 0) this.drawFault(fault, AXIS - 7, 7, "");
    }
  }

  private drawFault(fault: Fault, y: number, height: number, label: string): void {
    const { context: c, theme } = this;
    const x0 = Math.max(this.xOf(fault.at), GUTTER - 2);
    const x1 = Math.min(this.xOf(Math.min(fault.until, this.edge)), this.width + 2);
    const width = Math.max(2, x1 - x0);
    c.save();
    c.beginPath();
    c.rect(x0, y, width, height);
    c.clip();
    hatch(c, x0, y, width, height, fault.kind.type === "crash" ? 5 : 9, theme.ink);
    c.restore();
    c.strokeStyle = theme.ink;
    c.lineWidth = 1;
    c.strokeRect(x0, y, width, height);
    c.font = `600 11px ${theme.text}`;
    const labelWidth = c.measureText(label).width + 8;
    if (label === "" || width < labelWidth + 6) return;
    c.fillStyle = theme.paper;
    c.fillRect(x0 + 4, y + height - 14, labelWidth, 13);
    c.fillStyle = theme.ink;
    c.fillText(label, x0 + 8, y + height - 7);
  }

  private drawRequests(): void {
    const { player, view } = this;
    const last = Math.min(view.to, this.edge);
    for (const request of player.timeline.recording.history) {
      if (request.invoked > last || (request.returned ?? Infinity) < view.from) continue;
      this.drawRequest(request, last);
    }
  }

  private drawRequest(request: OpRecord, last: Time): void {
    const { context: c, theme, lanes, player } = this;
    const y = lanes.centre(lanes.servers + request.client);
    const x0 = this.xOf(request.invoked);
    const answered = request.returned !== null && request.returned <= last;
    const x1 = this.xOf(answered ? request.returned! : last);
    const width = Math.max(3, x1 - x0);
    const guilty = player.violation?.ops.includes(request.op) ?? false;
    c.fillStyle = theme.paper;
    c.strokeStyle = guilty ? theme.alarm : theme.soft;
    c.lineWidth = guilty ? 2 : 1;
    c.fillRect(x0, y - 8, width, 16);
    c.beginPath();
    c.moveTo(x1, y - 8);
    c.lineTo(x0, y - 8);
    c.lineTo(x0, y + 8);
    c.lineTo(x1, y + 8);
    if (answered) c.closePath();
    c.stroke();
    const label = answered && request.action.type === "get" ? describeRead(request) : shortAction(request.key, request.action);
    c.font = `11px ${theme.mono}`;
    if (c.measureText(label).width + 10 > width) return;
    c.fillStyle = theme.ink;
    c.fillText(label, Math.max(x0, GUTTER) + 5, y + 1);
  }

  private drawViolation(): void {
    const { violation } = this.player;
    if (!violation) return;
    const { context: c, theme, lanes } = this;
    const x = this.xOf(violation.at);
    c.fillStyle = theme.alarm;
    c.fillRect(x - 1, AXIS - 6, 2, lanes.height - OVERVIEW - AXIS + 6);
    c.beginPath();
    c.moveTo(x - 6, AXIS - 10);
    c.lineTo(x + 6, AXIS - 10);
    c.lineTo(x, AXIS);
    c.fill();
    c.strokeStyle = theme.alarm;
    c.lineWidth = 2;
    for (const node of violation.nodes) {
      c.beginPath();
      c.arc(x, lanes.centre(node), 9, 0, Math.PI * 2);
      c.stroke();
    }
  }

  private dimFuture(): void {
    const { context: c, theme, player } = this;
    const x = this.xOf(player.t);
    c.fillStyle = theme.paper;
    c.globalAlpha = 0.45;
    c.fillRect(x, AXIS, this.width - x, this.lanes.height);
    c.globalAlpha = 1;
  }

  private drawPlayhead(): void {
    const { context: c, theme, lanes } = this;
    const x = this.xOf(this.player.t);
    c.fillStyle = theme.ink;
    c.fillRect(x - 0.75, AXIS - 4, 1.5, lanes.height);
    c.beginPath();
    c.arc(x, AXIS - 4, 5, 0, Math.PI * 2);
    c.fill();
  }

  /** The whole run in one strip, with the visible stretch framed. */
  private drawOverview(): void {
    const { context: c, theme, lanes, player, view } = this;
    const { duration, faults } = player.scenario;
    const top = lanes.height - OVERVIEW + 5;
    const height = OVERVIEW - 8;
    const x = (t: Time) => GUTTER + (Math.min(t, this.edge) / duration) * this.plotWidth;
    c.strokeStyle = theme.line;
    c.lineWidth = 1;
    c.strokeRect(GUTTER + 0.5, top + 0.5, this.plotWidth - 1, height - 1);
    c.fillStyle = theme.soft;
    c.globalAlpha = 0.4;
    for (const fault of faults) {
      if (fault.at < this.edge) c.fillRect(x(fault.at), top + 3, Math.max(1, x(fault.until) - x(fault.at)), height - 6);
    }
    c.globalAlpha = 1;
    if (player.violation) {
      c.fillStyle = theme.alarm;
      c.fillRect(x(player.violation.at) - 1, top, 2, height);
    }
    c.fillStyle = theme.ink;
    c.fillRect(x(player.t) - 0.75, top, 1.5, height);
    c.strokeStyle = theme.ink;
    const from = GUTTER + (view.from / duration) * this.plotWidth;
    c.strokeRect(from + 0.5, top + 0.5, (view.span / duration) * this.plotWidth - 1, height - 1);
  }

  private line(x0: number, y0: number, x1: number, y1: number): void {
    const { context: c } = this;
    c.beginPath();
    c.moveTo(x0, y0);
    c.lineTo(x1, y1);
    c.stroke();
  }
}

/** Routine traffic is drawn faintly so that votes and data stand out. */
function isQuiet({ kind }: Flight): boolean {
  return kind === "heartbeat" || kind === "appendReply";
}

/** How far along its path a message got. */
export function reachOf({ fate }: Flight): number {
  if (fate === "blocked") return 0.5;
  return fate === "lost" ? 0.6 : 1;
}

function looksSame(a: NodeFrame, b: NodeFrame): boolean {
  return a.status === b.status && a.role === b.role && a.term === b.term;
}

function describeRead({ key, action, value }: OpRecord): string {
  return `${shortAction(key, action).slice(0, -1)} is ${value.length === 0 ? "empty" : value.join(" ")}`;
}

function hatch(c: CanvasRenderingContext2D, x: number, y: number, width: number, height: number, gap: number, colour: string): void {
  c.strokeStyle = colour;
  c.lineWidth = 1;
  c.globalAlpha = 0.45;
  c.beginPath();
  // Anchored to the canvas rather than to the fault, so that touching faults line up.
  for (let start = Math.floor((x - height) / gap) * gap; start < x + width; start += gap) {
    c.moveTo(start, y + height);
    c.lineTo(start + height, y);
  }
  c.stroke();
  c.globalAlpha = 1;
}
