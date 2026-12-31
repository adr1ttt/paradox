import init, * as wasm from "./pkg/wasm";
import wasmUrl from "./pkg/wasm_bg.wasm?url";
import type { Engine } from "./types";

export async function loadEngine(): Promise<Engine> {
  await init({ module_or_path: wasmUrl.startsWith("data:") ? decode(wasmUrl) : wasmUrl });
  return {
    bugs: () => JSON.parse(wasm.bugs()),
    record: (scenario) => JSON.parse(wasm.record(JSON.stringify(scenario))),
    generate: (seed, bug) => JSON.parse(wasm.generate(seed, bug ?? undefined)),
    hunt: (bug, firstSeed, runs) => JSON.parse(wasm.hunt(bug ?? undefined, firstSeed, runs)),
    shrinker(scenario) {
      const shrinker = new wasm.Shrinker(JSON.stringify(scenario));
      return {
        advance(runs) {
          const step = shrinker.advance(runs);
          return step === undefined ? null : JSON.parse(step);
        },
        done: () => shrinker.done(),
        best: () => JSON.parse(shrinker.best()),
        free: () => shrinker.free(),
      };
    },
  };
}

/** The one-file page can't fetch, not even a data URL, under a strict CSP. */
function decode(dataUrl: string): Uint8Array {
  const text = atob(dataUrl.slice(dataUrl.indexOf(",") + 1));
  return Uint8Array.from(text, (char) => char.charCodeAt(0));
}
