import { expect, type Route, test } from "@playwright/test";
import { checkScreen, goTo } from "./screens.ts";

for (const path of ["/", "/settings"]) {
  test(`${path} works for everyone`, async ({ page }) => {
    const errors: string[] = [];
    page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
    await page.goto(path);
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    await checkScreen(page);
    expect(errors).toEqual([]);
  });
}

test("with a slow server, screens open at once and show the shape of what comes", async ({
  page,
}) => {
  const { promise: waiting, resolve: answer } = Promise.withResolvers<void>();
  const hold = async (route: Route) => {
    await waiting;
    await route.continue();
  };
  await page.route(/\/api\/(me|devices)/, hold);
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "My files" })).toBeVisible();
  await page.route("/api/start", hold);
  await goTo(page, "Settings");
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
  const skeleton = page.getByRole("status", { name: "Loading" });
  await expect(skeleton).toHaveCount(2);
  await checkScreen(page);
  answer();
  await expect(page.getByText("This device ·")).toBeVisible();
  await expect(skeleton).toHaveCount(0);
});

test("a page that breaks says so, and why in the log of the server", async ({ page }) => {
  await page.route(/\/api\/folders\//, async (route) => {
    const answer = await route.fetch();
    const { items: _, ...folder } = await answer.json();
    const changedAt = "2026-05-01T10:00:00Z";
    const twice = { id: "same", name: "Twice", changedAt, bytes: 1, tags: [] };
    await route.fulfill({ json: { ...folder, items: [twice, twice] } });
  });
  const told = page.waitForRequest("/api/broken");
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Something went wrong" })).toBeVisible();
  const { page: where, why } = (await told).postDataJSON();
  expect([where, why]).toEqual(["/", expect.stringContaining("each_key_duplicate")]);
  await checkScreen(page);
  await page.unroute(/\/api\/folders\//);
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(page.getByRole("heading", { name: "My files" })).toBeVisible();
});

test("an address that does not exist is no news for the log", async ({ page }) => {
  let told = false;
  page.on("request", (request) => (told ||= request.url().endsWith("/api/broken")));
  await page.goto("/undefined", { waitUntil: "networkidle" });
  await expect(page.getByRole("heading", { name: "Page not found" })).toBeVisible();
  expect(told).toBe(false);
});

test("all places are loaded before somebody goes there", async ({ page }) => {
  await page.goto("/", { waitUntil: "networkidle" });
  await page.route("/api/**", (route) => route.abort());
  await goTo(page, "Settings");
  await expect(page.getByText("This device ·")).toBeVisible();
  await goTo(page, "Admin");
  await expect(page.getByRole("listitem").first()).toBeVisible();
});

test("the places can be pressed wherever a long list stands", async ({ page, isMobile }) => {
  test.skip(!isMobile, "only phones have them on top of the list");
  const line = { name: "Ida", email: "", isAdmin: false, isOff: false, lastSeenAt: null };
  const people = Array.from({ length: 40 }, (_, id) => ({ ...line, id, invitedUntil: null }));
  await page.route("/api/admin/people?*", (route) => route.fulfill({ json: people }));
  await page.goto("/admin");
  await expect(page.getByRole("listitem")).toHaveCount(40);
  const covered = await page.evaluate(() => {
    const link = document.querySelector('nav a[href="/shared"]')!;
    const { x, y, width, height } = link.getBoundingClientRect();
    return Array.from({ length: 100 }, (_, step) => {
      window.scrollTo(0, step);
      const onTop = document.elementFromPoint(x + width / 2, y + height / 2);
      return link.contains(onTop) ? undefined : onTop?.outerHTML;
    }).filter(Boolean);
  });
  expect(covered).toEqual([]);
});

test("the gesture line and the camera of a phone cover nothing", async ({ page, isMobile }) => {
  test.skip(!isMobile, "only phones have them");
  const chrome = await page.context().newCDPSession(page);
  const keepsForItself = (insets: { top?: number; bottom?: number; bottomMax: number }) =>
    chrome.send("Emulation.setSafeAreaInsetsOverride", { insets });
  await page.goto("/settings");
  const place = page.getByRole("link", { name: "Shared" });
  const height = page.viewportSize()!.height;
  // Chrome's own bar is there, then it goes away while scrolling, and the line is over the page.
  for (const bottom of [0, 24]) {
    await keepsForItself({ bottom, bottomMax: 24 });
    const { y, height: tall } = (await place.boundingBox())!;
    expect(y + tall).toBe(height - bottom);
  }
  await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
  const last = (await page.getByText("Dark", { exact: true }).boundingBox())!;
  expect(last.y + last.height).toBeLessThan((await place.boundingBox())!.y);

  await keepsForItself({ top: 40, bottomMax: 0 });
  const title = (await page.getByRole("heading", { name: "Settings" }).boundingBox())!;
  expect(title.y).toBeGreaterThan(40);
});

test("a press next to a menu closes it, and does nothing else", async ({ page, isMobile }) => {
  await page.goto("/");
  await page.getByRole("button", { name: isMobile ? "More" : "Upload", exact: true }).click();
  await expect(page.getByRole("menu")).toBeVisible();
  const search = page.getByRole(isMobile ? "link" : "searchbox", { name: "Search files" });
  const { x, y, width, height } = (await search.boundingBox())!;
  await page.mouse.click(x + width / 2, y + height / 2);
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect(search).not.toBeFocused();
  await expect(page).toHaveURL("/");
});

test("a drawer follows the finger", async ({ page, isMobile }) => {
  test.skip(!isMobile, "only phones have drawers");
  await page.goto("/");
  const more = page.getByRole("button", { name: "More", exact: true });
  const title = page.getByRole("dialog").getByRole("heading", { name: "More" });
  const finger = await page.context().newCDPSession(page);
  const touch = (type: string, ...touchPoints: { x: number; y: number }[]) =>
    finger.send("Input.dispatchTouchEvent", { type: type as "touchMove", touchPoints });
  async function pull(far: number) {
    const { x, y } = (await title.boundingBox())!;
    await touch("touchStart", { x: x + 5, y });
    for (let part = 1; part <= 10; part++) {
      await touch("touchMove", { x: x + 5, y: y + (far * part) / 10 });
      await page.waitForTimeout(20);
    }
    const now = (await title.boundingBox())!.y - y;
    await page.waitForTimeout(100);
    await touch("touchEnd");
    return now;
  }
  await more.click();
  await expect(title).toBeInViewport();
  await checkScreen(page);
  const { width } = page.viewportSize()!;
  expect((await page.getByRole("menu").boundingBox())!.width).toBe(width);

  const { y } = (await title.boundingBox())!;
  expect(await pull(60)).toBeGreaterThan(30);
  await expect.poll(async () => (await title.boundingBox())!.y, "it springs back").toBe(y);
  const drawer = await page.getByRole("dialog").elementHandle();
  await pull(300);
  await expect(title).toHaveCount(0);
  // The browser may say that it moved when it is already gone.
  const errors: string[] = [];
  page.on("pageerror", ({ message }) => errors.push(message));
  await drawer!.dispatchEvent("scroll");
  await more.click();
  await expect(title).toBeInViewport();
  expect(errors).toEqual([]);
});

test("the side bar switch is remembered, and does not move away", async ({ page, isMobile }) => {
  test.skip(isMobile, "phones have the places at the bottom");
  await page.goto("/");
  const bar = page.getByRole("navigation");
  await expect(bar).toHaveCSS("width", "104px");
  await page.getByRole("button", { name: "Expand sidebar" }).click();
  await expect(bar).toHaveCSS("width", "240px");

  await page.goto("/settings");
  await expect(bar).toHaveCSS("width", "240px");
  const button = page.getByRole("button", { name: "Collapse sidebar" });
  const next = { bar: await bar.boundingBox(), button: await button.boundingBox() };
  expect(next.button!.x - next.bar!.width).toBe(32);
});

test("another colour is remembered, and can be read", async ({ page }) => {
  const barOf = () =>
    page.evaluate(() => document.querySelector("meta[name=theme-color]")!.getAttribute("content"));
  await page.goto("/settings");
  const blue = await barOf();
  for (const name of ["Green", "Purple", "Brown", "Grey"]) {
    await page.getByText(name, { exact: true }).click();
    await checkScreen(page);
  }
  await page.getByText("Green", { exact: true }).click();
  const green = await barOf();
  expect(green).not.toBe(blue);
  await page.goto("/");
  await expect.poll(barOf).toBe(green);
  await expect(page.locator("html")).toHaveAttribute("data-theme", "green");
  await checkScreen(page);
});

test("dark colours are remembered", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto("/settings");
  await page.getByText("Dark", { exact: true }).click();
  await expect(page.locator("body")).toHaveCSS("background-color", "rgb(16, 20, 31)");
  await page.reload();
  await expect(page.locator("body")).toHaveCSS("background-color", "rgb(16, 20, 31)");
});

test("a part of the app gets lost on the way", async ({ page }) => {
  let starts = 0;
  await page.route("/", (route) => (starts++, route.continue()));
  await page.route("**/_app/immutable/entry/app.*.js", (route) =>
    starts > 1 ? route.continue() : route.abort(),
  );
  await page.goto("/");
  // It waits two seconds before it starts again.
  const heading = page.getByRole("heading", { name: "My files" });
  await expect(heading).toBeVisible({ timeout: 15_000 });
  expect(starts).toBe(2);
});
