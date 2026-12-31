// Drives the built page in a real browser: node test/smoke.mjs [dist-dir]
import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { chromium } from "playwright";
import { preview } from "vite";

const outDir = process.argv[2] ?? "dist";
const systemBrowser = "/opt/pw-browsers/chromium";

const server = await preview({ build: { outDir }, preview: { port: 4179 } });
const browser = await chromium.launch(existsSync(systemBrowser) ? { executablePath: systemBrowser } : {});
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
  const problems = [];
  page.on("console", (message) => message.type() === "error" && problems.push(message.text()));
  page.on("pageerror", (error) => problems.push(String(error)));

  const clock = async () => parseFloat(await page.locator(".clock").innerText());
  const button = (name) => page.getByRole("button", { name, exact: true });

  await page.goto(server.resolvedUrls.local[0]);
  await button("Go to the failure").click();
  await page.locator(".caption.broken").waitFor();

  await page.getByLabel("Planted mistake").selectOption("");
  await page.getByLabel("Playback speed").selectOption("1");
  await page.getByText(/leads term/).waitFor();
  await button("Crash the leader").click();
  await page.locator('.server[data-status="down"]').waitFor();
  const crashedAt = await clock();
  await page.waitForFunction((t) => parseFloat(document.querySelector(".clock").textContent) > t + 0.5, crashedAt);

  await page.locator(".diagram").focus();
  await page.keyboard.press("Home");
  await page.getByText("0.0000 s", { exact: true }).waitFor();
  assert.equal(await page.locator('.server[data-status="down"]').count(), 0, "the crash is undone at time 0");

  await page.getByLabel("Planted mistake").selectOption("unsyncedVote");
  await button("Hunt for a failure").click();
  await page.getByText(/^Run .* broke\. Cut from/).waitFor({ timeout: 90_000 });
  await page.locator(".story .violation").waitFor();
  console.log(await page.locator(".progress").innerText());

  assert.deepEqual(problems, []);
  console.log("The page works.");
} finally {
  await browser.close();
  await server.close();
}
