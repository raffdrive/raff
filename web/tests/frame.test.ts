import { expect, type Route, test } from "@playwright/test";
import { checkScreen } from "./screens.ts";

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
  await page.getByRole("link", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
  const bones = page.getByRole("status", { name: "Loading" });
  await expect(bones).toHaveCount(2);
  await checkScreen(page);
  answer();
  await expect(page.getByText("This device ·")).toBeVisible();
  await expect(bones).toHaveCount(0);
});

test("all places are loaded before somebody goes there", async ({ page }) => {
  await page.goto("/", { waitUntil: "networkidle" });
  await page.route("/api/**", (route) => route.abort());
  await page.getByRole("link", { name: "Settings" }).click();
  await expect(page.getByText("This device ·")).toBeVisible();
  await page.getByRole("link", { name: "Admin" }).click();
  await expect(page.getByText("sam@example.com")).toBeVisible();
});

test("the places can be pressed wherever a long list stands", async ({ page, isMobile }) => {
  test.skip(!isMobile, "only phones have them on top of the list");
  const line = { name: "Ida", email: "", isAdmin: false, isOff: false, lastSeenAt: null };
  const people = Array.from({ length: 40 }, (_, id) => ({ ...line, id, invitedUntil: null }));
  await page.route("/api/admin/people?*", (route) => route.fulfill({ json: people }));
  await page.goto("/admin");
  await expect(page.getByRole("listitem")).toHaveCount(40);
  const covered = await page.evaluate(() => {
    const link = document.querySelector('nav a[href="/settings"]')!;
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
  const place = page.getByRole("link", { name: "Settings" });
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
  await expect(page.getByRole("heading", { name: "Settings" })).toHaveCSS("padding-top", "40px");
});

test("the side bar switch is remembered, and does not move away", async ({ page, isMobile }) => {
  test.skip(isMobile, "phones have the places at the bottom");
  await page.goto("/");
  const bar = page.getByRole("navigation");
  await expect(bar).toHaveCSS("width", "104px");
  await page.getByRole("button", { name: "Make the side bar wide" }).click();
  await expect(bar).toHaveCSS("width", "240px");

  await page.goto("/settings");
  await expect(bar).toHaveCSS("width", "240px");
  const button = page.getByRole("button", { name: "Make the side bar slim" });
  const next = { bar: await bar.boundingBox(), button: await button.boundingBox() };
  expect(next.button!.x - next.bar!.width).toBe(32);
});

test("dark colours are remembered", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto("/settings");
  await page.getByText("Dark", { exact: true }).click();
  await expect(page.locator("body")).toHaveCSS("background-color", "rgb(16, 20, 31)");
  await page.reload();
  await expect(page.locator("body")).toHaveCSS("background-color", "rgb(16, 20, 31)");
});
