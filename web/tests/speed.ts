import { expect, type Page, test } from "@playwright/test";

/** What somebody feels with a middling phone, outside. `./check speed` fills the Raff before. */
test.beforeEach(async ({ page }) => {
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
      if (document.querySelector("h1") && !document.querySelector("[role=status]"))
        window.ready ??= now;
    });
  });
});

declare global {
  interface Window {
    /** When the first shapes could be seen, and when everything was there. */
    shape?: number;
    ready?: number;
  }
}

const times: Record<string, number[]> = {};
const note = (what: string, ms: number) => (times[what] ??= []).push(ms);

async function openRaff(page: Page, how: string) {
  await page.goto("/settings", { waitUntil: "networkidle" });
  const [shape, ready] = await page.evaluate(() => [window.shape!, window.ready!]);
  note(`${how}: first shapes`, shape!);
  note(`${how}: everything`, ready!);
}

for (let round = 0; round < 5; round++) {
  test(`round ${round}`, async ({ page }) => {
    await openRaff(page, "the very first time");
    await openRaff(page, "the next time");
    for (const place of ["Files", "Admin", "Settings"]) {
      const link = page.getByRole("link", { name: place });
      const ms = await link.evaluate(async (pressed: HTMLAnchorElement) => {
        const start = performance.now();
        pressed.click();
        do await new Promise(requestAnimationFrame);
        while (pressed.ariaCurrent !== "page" || document.querySelector("[role=status]"));
        return performance.now() - start;
      });
      note(`going to ${place}`, ms);
    }
  });
}

/** Up to 100 ms feels like at once. Admin draws 100 people and may take a little longer. */
const limits = [500, 700, 300, 500, 100, 150, 100];

test.afterAll(() => {
  console.log("\nA phone with a slow processor, 80 ms away from the server:");
  for (const [n, [what, all]] of Object.entries(times).entries()) {
    const middle = Math.round(all.toSorted((a, b) => a - b)[all.length >> 1]!);
    const verdict = middle < limits[n]! ? "ok " : "BAD";
    console.log(verdict, what.padEnd(36), String(middle).padStart(5), "ms");
    expect.soft(middle, what).toBeLessThan(limits[n]!);
  }
});
