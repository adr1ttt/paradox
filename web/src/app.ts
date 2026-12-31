import { Actions } from "./actions";
import { el } from "./dom";
import { MS, seconds } from "./format";
import { Hunter } from "./hunter";
import { Player } from "./player";
import { freshScenario } from "./scenario";
import type { BugId, Engine, Scenario } from "./types";
import { Diagram } from "./view/diagram";
import { HuntPanel } from "./view/hunt-panel";
import { legend } from "./view/legend";
import { attachScrubber } from "./view/scrubber";
import { sharing } from "./view/sharing";
import { Stage } from "./view/stage";
import { StoryPanel } from "./view/story-panel";
import { readTheme } from "./view/theme";
import { Toolbar } from "./view/toolbar";
import { Transport } from "./view/transport";

/** Opening on the failure itself hides what led to it, so start a bit earlier. */
const RUN_UP = 250 * MS;

const randomSeed = () => Math.floor(Math.random() * 2 ** 40);

export function startApp(root: HTMLElement, engine: Engine, first: Scenario): void {
  const calm = matchMedia("(prefers-reduced-motion: reduce)");
  const player = new Player(engine);
  player.load(first);

  const actions = new Actions(player);
  const stageBox = el("div", { class: "stage" });
  const canvas = el("canvas", {
    class: "diagram",
    tabindex: 0,
    role: "slider",
    "aria-label": "Time in the run",
    "aria-valuemin": 0,
  });
  const diagram = new Diagram(canvas, player, readTheme());
  const stage = new Stage(stageBox, player, actions);
  const transport = new Transport(player, diagram);
  const toolbar = new Toolbar(actions, () => startCluster(huntPanel.picked));

  const huntPanel = new HuntPanel(engine.bugs(), {
    onPick: startCluster,
    onHunt: () => void openWhenFound(hunter.hunt(huntPanel.picked, randomSeed())),
    onStop: () => hunter.stop(),
  });
  const hunter = new Hunter(engine, (state) => huntPanel.show(state));
  const story = new StoryPanel(player, {
    onSeek: (t) => {
      player.playing = false;
      player.seek(t);
    },
    onShrink: () => void openWhenFound(hunter.shrink(player.scenario)),
  });

  root.append(
    el(
      "header",
      {},
      el("h1", {}, "Paradox"),
      el("p", {}, "Break a cluster of servers, then rewind to the moment it went wrong."),
      sharing(() => player.scenario, open),
    ),
    el(
      "main",
      {},
      el("div", { class: "bench" }, stageBox, toolbar.element, transport.element, canvas),
      el("aside", {}, huntPanel.element, story.element, legend()),
    ),
  );

  function open(scenario: Scenario): void {
    huntPanel.pick(scenario.bug);
    player.load(scenario);
    diagram.view.focus(player.violation?.at ?? 0, scenario.duration);
    player.seek((player.violation?.at ?? RUN_UP) - RUN_UP);
    player.playing = !calm.matches;
  }

  function startCluster(bug: BugId | null): void {
    hunter.stop();
    huntPanel.pick(bug);
    player.load(freshScenario(randomSeed(), bug), { live: true });
    diagram.view.fit(player.scenario.duration);
    player.playing = !calm.matches;
  }

  async function openWhenFound(search: Promise<Scenario | null>): Promise<void> {
    const scenario = await search;
    if (scenario) open(scenario);
  }

  function layout(): void {
    diagram.resize(canvas.parentElement!.clientWidth);
    stage.layout();
  }

  player.onRecording(() => {
    diagram.view.resize(player.scenario.duration);
    diagram.invalidate();
    story.refresh();
    if (!stage.fits(player.scenario)) layout();
  });

  new ResizeObserver(layout).observe(stageBox);
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => diagram.invalidate(readTheme()));
  attachScrubber(canvas, diagram, player);
  attachKeys(player, transport, diagram);

  let previous = performance.now();
  function frame(now: number): void {
    player.tick(Math.min(now - previous, 100));
    previous = now;
    if (player.playing) diagram.view.follow(player.t);
    diagram.draw();
    stage.draw();
    toolbar.draw();
    transport.draw();
    story.follow(player.t);
    canvas.ariaValueMax = String(player.scenario.duration);
    canvas.ariaValueNow = String(Math.round(player.t));
    canvas.ariaValueText = seconds(player.t);
    requestAnimationFrame(frame);
  }

  open(first);
  layout();
  requestAnimationFrame(frame);
}

function attachKeys(player: Player, transport: Transport, diagram: Diagram): void {
  const jump = (t: number) => {
    player.playing = false;
    player.seek(t);
  };
  const keys: Record<string, () => void> = {
    " ": () => player.toggle(),
    ArrowLeft: () => transport.step(-1),
    ArrowRight: () => transport.step(1),
    Home: () => jump(0),
    End: () => jump(Infinity),
    "+": () => diagram.view.zoom(0.5, player.t),
    "-": () => diagram.view.zoom(2, player.t),
  };
  document.addEventListener("keydown", (event) => {
    const target = event.target as HTMLElement;
    const owner = event.key === " " ? "button, select, summary" : "select, .menu";
    const action = keys[event.key];
    if (!action || target.closest(owner) || event.ctrlKey || event.metaKey || event.altKey) return;
    event.preventDefault();
    action();
  });
}
