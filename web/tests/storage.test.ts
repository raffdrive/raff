import AxeBuilder from "@axe-core/playwright";
import { expect, type Page } from "@playwright/test";
import { checkScreen, choose, goTo, line, newPerson, putFiles, test } from "./screens.ts";

test("what takes the space", async ({ browser, isMobile }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    "Films/Holiday.bin": "h".repeat(400_000),
    "Films/Party.bin": "p".repeat(100_000),
    "Plan.txt": "one",
    "Old.bin": "o".repeat(50_000),
  });
  await page.goto("/");
  await choose(page, "Old.bin", "Move to bin");
  await expect(line(page, "Old.bin")).toHaveCount(0);

  await goTo(page, "Storage");
  await expect(page.getByRole("heading", { name: "Storage", exact: true })).toBeVisible();
  const parts = page.getByRole("region", { name: "What takes the space" });
  await expect(parts.getByRole("heading")).toContainText("551 kB used");
  await expect(parts.getByRole("listitem").filter({ hasText: "Recycle bin" })).toContainText(
    "50 kB",
  );
  const lines = page.getByRole("row");
  await expect(lines).toHaveCount(3);
  await expect(lines.first()).toContainText("Holiday.bin");
  await checkScreen(page);

  await page.getByText("Folders", { exact: true }).click();
  await expect(lines).toHaveCount(1);
  await expect(lines).toContainText("500 kB");
  if (!isMobile) {
    await line(page, "Films").click({ position: { x: 400, y: 20 } });
    await expect(page.getByRole("complementary", { name: "Details" })).toContainText("500 kB");
    await page.keyboard.press("Escape");
  }

  // Nobody has to look for the way to more room.
  await page.getByText("Files", { exact: true }).last().click();
  await choose(page, "Holiday.bin", "Move to bin");
  await expect(lines).toHaveCount(2);
  await expect(parts.getByRole("listitem").filter({ hasText: "Recycle bin" })).toContainText(
    "450 kB",
  );
  await parts.getByRole("link", { name: "Recycle bin" }).click();
  await expect(lines).toHaveCount(2);
});

/** The side bar of somebody with so many bytes in their drive, and its box about them. */
async function slimBoxOf(page: Page, usedBytes: number, limitBytes: number | null) {
  await page.route("/api/drives", async (route) => {
    const answer = await route.fetch();
    const [mine] = await answer.json();
    await route.fulfill({ json: [{ ...mine, isMine: true, usedBytes, limitBytes }] });
  });
  await page.goto("/");
  const box = page.getByRole("link", { name: /^Storage/ });
  await expect(box.getByRole("status")).toHaveCount(0);
  return { box, bar: box.locator("[style]"), warning: box.locator("svg") };
}

async function boxOf(...all: Parameters<typeof slimBoxOf>) {
  const parts = await slimBoxOf(...all);
  await all[0].getByRole("button", { name: "Expand sidebar" }).click();
  return parts;
}

async function canBeRead(page: Page) {
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    const { violations } = await new AxeBuilder({ page })
      .include('nav [href="/storage"]')
      .analyze();
    expect(violations.map(({ help }) => `${colorScheme}: ${help}`)).toEqual([]);
  }
}

test.describe("the box in the wide side bar", () => {
  test.skip(({ isMobile }) => isMobile, "phones have the places at the bottom");

  test("says how much of the limit is used", async ({ browser }) => {
    const { page } = await newPerson(browser);
    const { box, bar, warning } = await boxOf(page, 2.4e9, 10e9);
    await expect(box).toHaveText("Storage 2.4 GB of 10 GB used");
    await expect(bar).toHaveAttribute("style", "width: 24%;");
    await expect(warning).toHaveCount(0);
    await canBeRead(page);
    await box.click();
    await expect(page.getByRole("heading", { name: "Storage", exact: true })).toBeVisible();
    await canBeRead(page);

    await page.unroute("/api/drives");
    await page.route("/api/drives", (route) => route.abort());
    await page.reload();
    // Without an answer it is still the way there.
    await expect(box).toHaveText("Storage", { timeout: 15_000 });
  });

  test("warns when it is almost full", async ({ browser }) => {
    const { page } = await newPerson(browser);
    const { box, bar, warning } = await boxOf(page, 9.6e9, 10e9);
    await expect(box).toHaveText("Storage 9.6 GB of 10 GB used");
    await expect(bar).toHaveAttribute("style", "width: 96%;");
    await expect(warning).toBeVisible();
    await canBeRead(page);
  });

  test("tells an admin without a limit what is left on the disk", async ({ page }) => {
    await page.route("/api/admin/storage", (route) =>
      route.fulfill({
        json: { limitBytes: null, isFixed: false, diskFree: 900e9, diskBytes: 2e12 },
      }),
    );
    const { box, bar } = await boxOf(page, 300e9, null);
    await expect(box).toHaveText("Storage 300 GB used, 900 GB free");
    await expect(bar).toHaveAttribute("style", "width: 25%;");
    await canBeRead(page);
  });

  test("tells nobody else about the disk", async ({ browser }) => {
    const { page } = await newPerson(browser);
    let asked = false;
    page.on("request", (request) => (asked ||= request.url().endsWith("/api/admin/storage")));
    const { box, bar } = await boxOf(page, 300e9, null);
    await expect(box).toHaveText("Storage 300 GB used");
    await expect(bar).toHaveCount(0);
    expect(asked).toBe(false);
  });
});

test.describe("the box in the slim side bar", () => {
  test.skip(({ isMobile }) => isMobile, "phones have the places at the bottom");

  test("says what is used, and warns when it is almost full", async ({ browser }) => {
    const { page } = await newPerson(browser);
    const { box, bar, warning } = await slimBoxOf(page, 2.4e9, 10e9);
    await expect(box).toHaveText("2.4 GB");
    await expect(box).toHaveAccessibleName("Storage: 2.4 GB of 10 GB used");
    await expect(bar).toHaveAttribute("style", "width: 24%;");
    await expect(warning).toHaveCount(0);
    await canBeRead(page);

    await page.unroute("/api/drives");
    await slimBoxOf(page, 9.6e9, 10e9);
    await expect(box).toHaveText("9.6 GB");
    await expect(warning).toBeVisible();
    await box.click();
    await expect(page.getByRole("heading", { name: "Storage", exact: true })).toBeVisible();
    await canBeRead(page);

    // A tablet has no other one.
    await page.setViewportSize({ width: 800, height: 1100 });
    await expect(box).toHaveText("9.6 GB");

    await page.unroute("/api/drives");
    await page.route("/api/drives", (route) => route.abort());
    await page.reload();
    await expect(box).toHaveText("Storage", { timeout: 15_000 });
  });

  test("has no bar if nothing ends", async ({ browser }) => {
    const { page } = await newPerson(browser);
    const { box, bar } = await slimBoxOf(page, 300e9, null);
    await expect(box).toHaveText("300 GB");
    await expect(bar).toHaveCount(0);
  });
});
