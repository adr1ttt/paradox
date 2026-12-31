import { clientName, duration, keyName, listed, serverName } from "./format";
import { UNTIL_HEALED } from "./scenario";
import type { Timeline } from "./timeline";
import type { Fault, Op, Rule, Scenario, Time } from "./types";

export interface StoryLine {
  at: Time;
  kind: "fault" | "op" | "leader" | "violation";
  text: string;
}

export const RULES: Record<Rule, string> = {
  electionSafety: "Two leaders in one term",
  leaderCompleteness: "A leader without all the confirmed data",
  stateMachineSafety: "Servers disagree about the data",
  linearizability: "A client got a wrong answer",
};

export function eventCount(scenario: Scenario): number {
  return scenario.faults.length + scenario.ops.length;
}

/** The run retold in order, up to the moment it broke. */
export function tellStory(timeline: Timeline): StoryLine[] {
  const { scenario, history, violation } = timeline.recording;
  const lines: StoryLine[] = [
    ...scenario.faults.map((fault) => ({ at: fault.at, kind: "fault" as const, text: describeFault(fault, scenario.nodes) })),
    ...history.map((run) => ({ at: run.invoked, kind: "op" as const, text: describeOp(scenario.ops[run.op]) })),
    ...elections(timeline),
  ];
  const end = violation?.at ?? scenario.duration;
  const told = lines.filter((line) => line.at <= end).sort((a, b) => a.at - b.at);
  if (violation) told.push({ at: violation.at, kind: "violation", text: `${RULES[violation.rule]}.` });
  return told;
}

function elections(timeline: Timeline): StoryLine[] {
  const lines: StoryLine[] = [];
  for (let node = 0; node < timeline.recording.scenario.nodes; node++) {
    let led = 0;
    for (const frame of timeline.framesOf(node)) {
      if (frame.role !== "leader" || frame.term === led) continue;
      led = frame.term;
      lines.push({ at: frame.at, kind: "leader", text: `${serverName(node)} becomes leader for term ${led}.` });
    }
  }
  return lines;
}

export function describeOp({ client, key, action }: Op): string {
  const who = clientName(client);
  switch (action.type) {
    case "get":
      return `${who} reads ${keyName(key)}.`;
    case "put":
      return `${who} sets ${keyName(key)} to ${action.value}.`;
    case "append":
      return `${who} adds ${action.value} to ${keyName(key)}.`;
  }
}

export function describeFault({ at, until, kind }: Fault, servers: number): string {
  const healed = until < UNTIL_HEALED;
  const lasting = healed ? ` for ${duration(until - at)}` : "";
  const name = (id: number) => (id < servers ? serverName(id) : clientName(id - servers));
  switch (kind.type) {
    case "crash":
      return `${name(kind.node)} crashes${healed ? ` and restarts ${duration(until - at)} later` : ""}.`;
    case "pause":
      return `${name(kind.node)} freezes${lasting}.`;
    case "partition": {
      const others = Array.from({ length: servers }, (_, id) => id).filter((id) => !kind.side.includes(id));
      const cutOff = kind.side.length <= others.length ? kind.side : others;
      return `The network cuts ${listed([...cutOff].sort().map(name))} off from the other servers${lasting}.`;
    }
    case "cut":
      return `Messages from ${name(kind.from)} to ${name(kind.to)} stop arriving${lasting}.`;
    case "slow":
      return `Messages from ${name(kind.from)} to ${name(kind.to)} take up to ${duration(kind.extra)} longer${lasting}.`;
    case "flaky":
      return `The network ${flakiness(kind.drop, kind.duplicate)}${lasting}.`;
    case "clock":
      return `The clock of ${name(kind.node)} runs at ${Number((kind.permille / 1000).toFixed(2))}x speed${lasting}.`;
  }
}

function flakiness(drop: number, duplicate: number): string {
  if (drop === 0 && duplicate === 0) return "keeps every message";
  const parts = [];
  if (drop > 0) parts.push(`loses ${drop}%`);
  if (duplicate > 0) parts.push(`repeats ${duplicate}%`);
  return `${parts.join(" and ")} of messages`;
}
