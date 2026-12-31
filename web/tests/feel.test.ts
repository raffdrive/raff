import { expect, type Page, type Request } from "@playwright/test";
import { areRead, goTo, newPerson, putFiles, test } from "./screens.ts";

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
        // The button at the bottom of the screen stays there. Chrome counts it anyway when the page
        // behind it gets shorter.
        if (sources.every(({ node }) => node?.parentElement?.closest(".sticky"))) continue;
        const what = sources.map(({ node }) => node?.textContent?.trim().slice(0, 40));
        if (value > 0.001) window.moved.push(`${value.toFixed(3)}: ${what.join(", ")}`);
      }
    }).observe({ type: "layout-shift", buffered: true });
    type Shift = { value: number; sources: { node?: Node }[] };

    let hadBones = false;
    requestAnimationFrame(function look() {
      requestAnimationFrame(look);
      if (!document.body?.firstElementChild) return;
      const waiting = [...document.querySelectorAll(".skeleton, .skeleton-now")];
      const seen = waiting.some((skeleton) => Number(getComputedStyle(skeleton).opacity) > 0.05);
      const isEmpty = !document.querySelector("#frame, h1");
      if (isEmpty || (hadBones && waiting.length > 0 && !seen)) window.blinked++;
      hadBones = seen;
      if (seen) window.skeleton++;
    });
  });
}

const places = ["/", "/recent", "/starred", "/shared", "/links", "/trash", "/settings"];
places.push("/admin", "/admin/groups", "/admin/drives", "/admin/server");

for (const path of places) {
  test(`${path} comes without a jump, also from a slow server`, ({ page }) => isCalm(page, path));
}

test("a search comes without a jump, also from a slow server", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Owl.txt": "It flies at night.", "Birds.txt": "The barn owl is one." });
  await areRead(page);
  await isCalm(page, "/search?text=owl");
  // Without a name above them, what was found inside stands in the place of its skeleton too.
  await isCalm(page, "/search?text=barn");
});

async function isCalm(page: Page, path: string) {
  await watch(page);
  await page.route("/api/**", async (route) => {
    // The search inside files is slower, and what is about the same comes last.
    const asks = route.request().url();
    const wait = asks.includes("/similar") ? 750 : asks.includes("/inside") ? 500 : 250;
    await new Promise((later) => setTimeout(later, wait));
    await route.continue();
  });
  // The first time nobody knows how much is coming. From then on the skeleton has its size.
  for (const time of ["first", "second"]) {
    await page.goto(path, { waitUntil: "networkidle" });
    await expect(page.getByRole("status", { name: "Loading" })).toHaveCount(0);
    expect(await page.evaluate(() => window.blinked), `blinks, ${time} time`).toBe(0);
  }
  expect(await page.evaluate(() => window.moved)).toEqual([]);
}

test("going around shows no skeleton at all", async ({ page }) => {
  await watch(page);
  await page.goto("/", { waitUntil: "networkidle" });
  await page.evaluate(() => Object.assign(window, { moved: [], skeleton: 0 }));
  const all = ["Shared", "Recent", "Starred", "Tags", "Links", "Bin", "Settings", "Admin", "Files"];
  for (const place of all) {
    await goTo(page, place);
    await expect(page.locator(`nav [aria-current="page"]:visible`).first()).toBeVisible();
  }
  await goTo(page, "Admin");
  for (const part of ["Groups", "Drives", "Server", "People"]) {
    const link = page.getByRole("navigation", { name: "Admin" }).getByRole("link", { name: part });
    await link.click();
    await expect(link).toHaveAttribute("aria-current", "page");
  }
  expect(await page.evaluate(() => [window.skeleton, window.blinked])).toEqual([0, 0]);
});

test("the first screen is small", async ({ page }) => {
  const sizes: ReturnType<Request["sizes"]>[] = [];
  let requests = 0;
  page.on("requestfinished", (request) => {
    requests++;
    // What the server knows depends on what the other tests make meanwhile.
    if (!new URL(request.url()).pathname.startsWith("/api/")) sizes.push(request.sizes());
  });
  await page.goto("/", { waitUntil: "networkidle" });
  // The whole app with every place, but not the viewer for PDFs. More than this is slow on a phone
  // outside. Think twice before raising it. One is only for admins: how much is free on the disk.
  expect(requests).toBeLessThan(49);
  const bytes = (await Promise.all(sizes)).reduce((sum, one) => sum + one.responseBodySize, 0);
  expect(bytes / 1000).toBeLessThan(256);
});
