// What a person can do to the cluster at the moment on screen.

import { serverName } from "./format";
import { activeFaults, blocks, isBlocked, isolates } from "./network";
import type { Player } from "./player";
import { addFaults, addOp, heal, isActive, nextValue } from "./scenario";
import type { FaultKind, NodeId } from "./types";
import type { MenuItem } from "./view/menu";

export class Actions {
  constructor(private readonly player: Player) {}

  /** The leader with the highest term, which is the real one if there are two. */
  leader(): NodeId | null {
    const { timeline, t, scenario } = this.player;
    const leaders = Array.from({ length: scenario.nodes }, (_, node) => timeline.frameAt(node, t))
      .filter((frame) => frame.role === "leader" && frame.status !== "down")
      .sort((a, b) => b.term - a.term);
    return leaders[0]?.node ?? null;
  }

  hasFaults(): boolean {
    return this.player.scenario.faults.some((fault) => isActive(fault, this.player.t));
  }

  crash = (node: NodeId) => this.add({ type: "crash", node });
  isolate = (node: NodeId) => this.add({ type: "partition", side: [node] });
  split = (side: NodeId[]) => this.add({ type: "partition", side });
  healAll = () => this.heal(() => true);

  write(): void {
    this.player.edit((scenario, t) => {
      const value = nextValue(scenario);
      return addOp(scenario, t, value % scenario.clients, 0, { type: "append", value });
    });
  }

  forServer(node: NodeId): MenuItem[] {
    const { scenario, t } = this.player;
    const name = serverName(node);
    const active = activeFaults(scenario, t);
    const crashed = (kind: FaultKind) => kind.type === "crash" && kind.node === node;
    const frozen = (kind: FaultKind) => kind.type === "pause" && kind.node === node;
    const alone = (kind: FaultKind) => isolates(kind, node, scenario.nodes);
    if (active.some(crashed)) return [{ label: `Restart ${name}`, run: () => this.heal(crashed) }];
    return [
      { label: `Crash ${name}`, run: () => this.crash(node) },
      active.some(frozen)
        ? { label: `Unfreeze ${name}`, run: () => this.heal(frozen) }
        : { label: `Freeze ${name}`, run: () => this.add({ type: "pause", node }) },
      active.some(alone)
        ? { label: `Reconnect ${name}`, run: () => this.heal(alone) }
        : { label: `Cut ${name} off`, run: () => this.isolate(node) },
    ];
  }

  forLink(a: NodeId, b: NodeId): MenuItem[] {
    const { scenario, t } = this.player;
    const active = activeFaults(scenario, t);
    const between = `between ${serverName(a)} and ${serverName(b)}`;
    const cuts = (kind: FaultKind) => blocks(kind, a, b, scenario.nodes) || blocks(kind, b, a, scenario.nodes);
    if (isBlocked(active, a, b, scenario.nodes) || isBlocked(active, b, a, scenario.nodes)) {
      return [{ label: `Repair the link ${between}`, run: () => this.heal(cuts) }];
    }
    const cut = (from: NodeId, to: NodeId): FaultKind => ({ type: "cut", from, to });
    return [
      { label: `Cut the link ${between}`, run: () => this.add(cut(a, b), cut(b, a)) },
      { label: `Cut only ${serverName(a)} to ${serverName(b)}`, run: () => this.add(cut(a, b)) },
      { label: `Cut only ${serverName(b)} to ${serverName(a)}`, run: () => this.add(cut(b, a)) },
    ];
  }

  private add(...kinds: FaultKind[]): void {
    this.player.edit((scenario, t) => addFaults(scenario, t, kinds));
  }

  private heal(matches: (kind: FaultKind) => boolean): void {
    this.player.edit((scenario, t) => heal(scenario, t, matches));
  }
}
