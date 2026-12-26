import { expect, type Page, test } from "@playwright/test";

declare global {
  interface Window {
    /** What moved by itself, and how much of the screen. */
    moved: string[];
    /** Moments without anything on the screen, or with a skeleton that went away and came back. */
    blinked: number;
    /** How often a skeleton could be seen. */
    skeleton: number;
  }
}

/** Looks at every single picture that the browser draws. */
async function watch(page: Page) {
  await page.addInitScript(() => {
    Object.assign(window, { moved: [], blinked: 0, skeleton: 0 });
    new PerformanceObserver((list) => {
      for (const { value, sources } of list.getEntries() as unknown as Shift[]) {
        const what = sources.map(({ node }) => node?.textContent?.trim().slice(0, 40));
        if (value > 0.001) window.moved.push(`${value.toFixed(3)}: ${what.join(", ")}`);
      }
    }).observe({ type: "layout-shift", buffered: true });
    type Shift = { value: number; sources: { node?: Node }[] };

    let hadBones = false;
    requestAnimationFrame(function look() {
      requestAnimationFrame(look);
      if (!document.body?.firstElementChild) return;
      const waiting = [...document.querySelectorAll("[role=status], #frame .skeleton")];
      const seen = waiting.some((skeleton) => Number(getComputedStyle(skeleton).opacity) > 0.05);
      const isEmpty = !document.querySelector("#frame, h1");
      if (isEmpty || (hadBones && waiting.length > 0 && !seen)) window.blinked++;
      hadBones = seen;
      if (seen) window.skeleton++;
    });
  });
}

const places = ["/", "/settings", "/admin", "/admin/server"];

for (const path of places) {
  test(`${path} comes without a jump, also from a slow server`, async ({ page }) => {
    await watch(page);
    await page.route("/api/**", async (route) => {
      await new Promise((later) => setTimeout(later, 250));
      await route.continue();
    });
    // The first time nobody knows how much is coming. From then on the skeleton has its size.
    for (const time of ["first", "second"]) {
      await page.goto(path, { waitUntil: "networkidle" });
      await expect(page.getByRole("status", { name: "Loading" })).toHaveCount(0);
      expect(await page.evaluate(() => window.blinked), `blinks, ${time} time`).toBe(0);
    }
    expect(await page.evaluate(() => window.moved)).toEqual([]);
  });
}

test("going around shows no skeleton at all", async ({ page }) => {
  await watch(page);
  await page.goto("/", { waitUntil: "networkidle" });
  await page.evaluate(() => Object.assign(window, { moved: [], skeleton: 0 }));
  for (const place of ["Settings", "Admin", "Server", "People", "Files", "Settings"]) {
    await page.getByRole("link", { name: place }).click();
    await expect(page.getByRole("link", { name: place })).toHaveAttribute("aria-current", "page");
  }
  expect(await page.evaluate(() => [window.skeleton, window.blinked])).toEqual([0, 0]);
});

test("the first screen is small", async ({ page }) => {
  let [bytes, files] = [0, 0];
  page.on("requestfinished", async (request) => {
    files++;
    bytes += (await request.sizes()).responseBodySize;
  });
  await page.goto("/", { waitUntil: "networkidle" });
  // More than this is slow on a phone outside. Think twice before raising it.
  expect(files).toBeLessThan(30);
  expect(bytes / 1000).toBeLessThan(150);
});
