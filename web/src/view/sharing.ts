import { el, setText } from "../dom";
import { parseScenario, toHash } from "../share";
import type { Scenario } from "../types";

const LARGEST_FILE = 1_000_000;

/** Buttons that take a run out of the page and bring one back in. */
export function sharing(current: () => Scenario, onOpen: (scenario: Scenario) => void): HTMLElement {
  const status = el("span", { role: "status", class: "share-status" });
  const say = (text: string) => {
    setText(status, text);
    setTimeout(() => setText(status, ""), 4_000);
  };

  const copyLink = async () => {
    const hash = await toHash(current());
    history.replaceState(null, "", hash);
    try {
      await navigator.clipboard.writeText(location.href);
      say("Link copied");
    } catch {
      say("The link is in the address bar");
    }
  };

  const download = () => {
    const url = URL.createObjectURL(new Blob([JSON.stringify(current(), null, 2)], { type: "application/json" }));
    el("a", { href: url, download: "scenario.json" }).click();
    URL.revokeObjectURL(url);
  };

  const input = el("input", { type: "file", accept: ".json,application/json", hidden: true });
  input.onchange = async () => {
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    const scenario = file.size <= LARGEST_FILE ? parseScenario(await file.text()) : null;
    if (scenario) onOpen(scenario);
    else say("That file isn't a Paradox scenario");
  };

  // A sandboxed frame, such as a hosted preview, hides its address and blocks
  // downloads.
  const framed = window.self !== window.top;
  const outgoing = framed
    ? []
    : [
        el("button", { type: "button", onclick: copyLink }, "Copy link"),
        el("button", { type: "button", onclick: download }, "Download run"),
      ];

  return el(
    "div",
    { class: "sharing" },
    status,
    ...outgoing,
    el("button", { type: "button", onclick: () => input.click() }, "Open run"),
    input,
  );
}
