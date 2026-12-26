import { mkdir, writeFile } from "node:fs/promises";
import { expect, type Page, test } from "@playwright/test";
import { sam } from "../playwright.config.ts";
import { slowNetwork } from "./network.ts";
import { line, newPerson, progress, putFiles, upload } from "./screens.ts";

// What somebody feels with a middling phone, outside. `./check speed` fills the Raff before.
declare global {
  interface Window {
    /** When the first shapes could be seen, and when everything was there. */
    shape?: number;
    ready?: number;
  }
}

test.beforeAll(async ({ browser }) => {
  const page = await (await browser.newContext({ storageState: sam })).newPage();
  const some = (count: number, path: (n: number) => string) =>
    putFiles(
      page,
      Object.fromEntries(Array.from({ length: count }, (_, n) => [path(n), String(n)])),
    );
  await some(60, (n) => `Letter ${n}.txt`);
  await some(60, (n) => `Photos/IMG_${2000 + n}.jpg`);
  for (let k = 0; k < 10; k++) await some(1000, (n) => `Many/${k * 1000 + n}.txt`);
});

/** A middling phone outside. */
async function slowPhone(page: Page) {
  const phone = await page.context().newCDPSession(page);
  await phone.send("Emulation.setCPUThrottlingRate", { rate: 4 });
  await phone.send("Network.emulateNetworkConditions", {
    offline: false,
    latency: 80,
    downloadThroughput: 10e6 / 8,
    uploadThroughput: 5e6 / 8,
  });
  await page.addInitScript(() => {
    requestAnimationFrame(function look(now) {
      requestAnimationFrame(look);
      if (document.querySelector("#frame, h1")) window.shape ??= now;
      const waits = document.querySelector(".skeleton, .skeleton-now");
      if (document.querySelector("[role=row]") && !waits) window.ready ??= now;
    });
  });
}

const times = new Map<string, { limit: number; all: number[] }>();
function note(what: string, limit: number, ms: number) {
  if (!times.has(what)) times.set(what, { limit, all: [] });
  times.get(what)!.all.push(ms);
}

async function openRaff(page: Page, how: string, [shapes, everything]: [number, number]) {
  await page.goto("/", { waitUntil: "networkidle" });
  const [shape, ready] = await page.evaluate(() => [window.shape!, window.ready!]);
  note(`${how}: first shapes`, shapes, shape!);
  note(`${how}: all files on the screen`, everything, ready!);
}

/** Presses this link, and waits until the new place is complete. */
const press = (page: Page, name: string, inside = "main") =>
  page
    .locator(inside)
    .getByRole("link", { name, exact: true })
    .evaluate(async (link: HTMLAnchorElement) => {
      const start = performance.now();
      const goal = new URL(link.href).pathname;
      link.click();
      do await new Promise(requestAnimationFrame);
      while (location.pathname !== goal || document.querySelector(".skeleton, .skeleton-now"));
      return performance.now() - start;
    });

for (let round = 0; round < 5; round++) {
  test(`round ${round}`, async ({ page }) => {
    await slowPhone(page);
    await openRaff(page, "the very first time", [500, 900]);
    await openRaff(page, "the next time", [300, 400]);
    for (const place of ["Shared", "Recent", "Files"]) {
      note(`going to ${place}`, 100, await press(page, place, "nav"));
    }
    // Up to 100 ms feels like at once. A folder that nobody touched before has to ask the server.
    note("a folder, opened for the first time", 350, await press(page, "Photos"));
    await page.goBack();
    await line(page, "Photos").waitFor();
    note("the same folder again", 100, await press(page, "Photos"));
    await page.goBack();
    await line(page, "Many").waitFor();
    note("the first files of 10,000", 400, await press(page, "Many"));
    await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "10000");
    await page.evaluate(() => new Promise((done) => setTimeout(done, 500)));

    // Pushes the list up fast, like with a thumb, and looks at every picture.
    const seen = await page.evaluate(async () => {
      const start = performance.now();
      const all: { ms: number; isEmpty: boolean }[] = [];
      for (let last = start; last < start + 3000;) {
        window.scrollBy(0, 120);
        const now = await new Promise(requestAnimationFrame);
        const middle = document.elementFromPoint(innerWidth / 2, innerHeight / 2);
        all.push({ ms: now - last, isEmpty: !middle?.closest("[role=row]") });
        last = Math.max(now, last + 0.1);
      }
      return all;
    });
    const late = seen.filter(({ ms }) => ms > 34).length;
    const longest = Math.max(...seen.map(({ ms }) => ms));
    const empty = seen.filter(({ isEmpty }) => isEmpty).length;
    note("scrolling through 10,000: late pictures, %", 5, (late / seen.length) * 100);
    note("scrolling through 10,000: longest wait", 100, longest);
    note("scrolling through 10,000: empty places", 1, empty);
  });
}

test("50,000 files, a broken connection and a closed page", async ({ browser }, info) => {
  test.setTimeout(240_000);
  const folder = info.outputPath("Archive");
  for (let k = 0; k < 100; k++) {
    await mkdir(`${folder}/${k}`, { recursive: true });
    const names = Array.from({ length: 500 }, (_, n) => n);
    await Promise.all(names.map((n) => writeFile(`${folder}/${k}/${n}.txt`, `${k} ${n}`)));
  }
  const { page: before } = await newPerson(browser);
  using network = await slowNetwork(1.5e6);
  const often = { timeout: 60_000, intervals: [50] };
  let sent = 0;
  const count = (page: Page) =>
    page.on("response", async (answer) => {
      if (!answer.url().endsWith("/files")) return;
      // The page can close before we could read it.
      const saved = await answer.json().catch(() => []);
      sent += saved.length;
    });

  await before.goto(network.url);
  count(before);
  const start = Date.now();
  await upload(before, "Upload folder", folder);
  await expect.poll(progress(before), often).toBeGreaterThan(20);
  network.breaks();
  await expect(before.getByText("Offline", { exact: true })).toBeVisible();
  network.comesBack();
  await expect.poll(progress(before), often).toBeGreaterThan(50);
  await before.close();
  const first = sent;

  const page = await before.context().newPage();
  await page.goto(network.url);
  count(page);
  await upload(page, "Upload folder", folder);
  await expect(page.getByText(/files uploaded/)).toBeVisible({ timeout: 120_000 });
  const seconds = Math.round((Date.now() - start) / 1000);
  console.log(`\n50,000 files in ${seconds} s: ${first} at first, ${sent - first} after closing.`);
  expect(first).toBeGreaterThan(20_000);
  // What was on its way when the page closed may go twice. That is at most one bundle for each line.
  expect(sent).toBeGreaterThan(45_000);
  expect(sent).toBeLessThanOrEqual(54_000);
  await line(page, "Archive").getByRole("link").click();
  await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "100");
  await line(page, "7").getByRole("link").click();
  await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "500");
  await page.goto(network.url);
  const again = Date.now();
  await upload(page, "Upload folder", folder);
  await expect(page.getByText("Everything was there already")).toBeVisible({ timeout: 60_000 });
  console.log(`The same 50,000 once more: ${Math.round((Date.now() - again) / 1000)} s.`);
});

test.afterAll(() => {
  console.log("\nA phone with a slow processor, 80 ms away from the server:");
  for (const [what, { limit, all }] of times) {
    const middle = Math.round(all.toSorted((a, b) => a - b)[all.length >> 1]!);
    const verdict = middle < limit ? "ok " : "BAD";
    console.log(verdict, what.padEnd(46), String(middle).padStart(5));
    expect.soft(middle, what).toBeLessThan(limit);
  }
});
