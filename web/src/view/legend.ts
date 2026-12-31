import { el } from "../dom";

const ENTRIES: [mark: string, meaning: string][] = [
  ["leader", "Leader. The colour is its term."],
  ["candidate", "Asking for votes"],
  ["follower", "Follower"],
  ["fault", "Something is wrong with this server"],
  ["commit", "It learned that more data is safe"],
  ["message", "Message, from sender to receiver"],
  ["broken", "The moment a rule broke"],
];

export function legend(): HTMLElement {
  return el(
    "details",
    { class: "legend" },
    el("summary", {}, "How to read the diagram"),
    el("dl", {}, ...ENTRIES.map(([mark, meaning]) => el("div", {}, el("dt", { class: `mark-${mark}` }), el("dd", {}, meaning)))),
    el(
      "p",
      {},
      "Drag to move through time, scroll or pinch to zoom. Space plays, the arrow keys step from event to event.",
    ),
  );
}
