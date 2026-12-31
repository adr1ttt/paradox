import "./styles.css";
import { startApp } from "./app";
import { el } from "./dom";
import { loadEngine } from "./engine";
import landing from "./landing.json";
import { fromHash } from "./share";
import type { Scenario } from "./types";

const root = document.getElementById("app")!;

try {
  const engine = await loadEngine();
  const shared = await fromHash(location.hash);
  startApp(root, engine, shared ?? (landing as Scenario));
} catch (error) {
  root.append(el("p", { class: "failed" }, "The simulator didn't load. It needs a browser with WebAssembly."));
  throw error;
}
