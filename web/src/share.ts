import type { Scenario } from "./types";
import { isScenario } from "./validate";

const PREFIX = "#s=";

export async function toHash(scenario: Scenario): Promise<string> {
  const packed = await pipe(new TextEncoder().encode(JSON.stringify(scenario)), new CompressionStream("deflate-raw"));
  const text = btoa(Array.from(packed, (byte) => String.fromCharCode(byte)).join(""));
  return PREFIX + text.replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
}

/** `null` if the hash holds no usable scenario. */
export async function fromHash(hash: string): Promise<Scenario | null> {
  if (!hash.startsWith(PREFIX)) return null;
  try {
    const text = atob(hash.slice(PREFIX.length).replaceAll("-", "+").replaceAll("_", "/"));
    const packed = Uint8Array.from(text, (char) => char.charCodeAt(0));
    return parseScenario(new TextDecoder().decode(await pipe(packed, new DecompressionStream("deflate-raw"))));
  } catch {
    return null;
  }
}

export function parseScenario(json: string): Scenario | null {
  try {
    const value: unknown = JSON.parse(json);
    return isScenario(value) ? value : null;
  } catch {
    return null;
  }
}

async function pipe(bytes: Uint8Array<ArrayBuffer>, transform: CompressionStream | DecompressionStream): Promise<Uint8Array> {
  const stream = new Blob([bytes]).stream().pipeThrough(transform);
  return new Uint8Array(await new Response(stream).arrayBuffer());
}
