import { readFileSync } from "node:fs";
import { expect, type Page } from "@playwright/test";
import { checkScreen, line, newPerson, putFiles, test } from "./screens.ts";

const costs = readFileSync(new URL("files/costs.xlsx", import.meta.url));

const viewerOf = (page: Page) => page.getByRole("dialog").first();
const open = async (page: Page, name: string) => line(page, name).getByRole("link").click();

test("an Excel file with its sheets", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "costs.xlsx": costs });
  await page.reload();
  await open(page, "costs.xlsx");
  const viewer = viewerOf(page);
  const cell = (name: string) => viewer.getByRole("gridcell", { name, exact: true }).first();
  await expect(viewer.getByRole("columnheader", { name: "What" })).toBeVisible();
  await expect(cell("Boat")).toBeVisible();
  const table = viewer.getByRole("grid", { name: "costs.xlsx" });
  await expect(table).toContainText("€ 34.25");
  await expect(table).toContainText("70%");
  await expect(table).toContainText("1 May 2026");
  await checkScreen(page);

  // The first key only shows where somebody is.
  await table.press("ArrowDown");
  await expect(viewer.locator("p[aria-live]")).toHaveText("Boat");

  // A long text is cut off, until somebody presses it. Then the keys go on from there.
  await viewer
    .getByRole("gridcell", { name: /^Tickets/ })
    .first()
    .click();
  await expect(viewer.locator("p[aria-live]")).toHaveText(/who comes along on Friday$/);
  await page.keyboard.press("ArrowUp");
  await expect(viewer.locator("p[aria-live]")).toHaveText("Bread and olives");
  await expect(table).toBeVisible();

  await expect(viewer.getByRole("button", { name: "Secret" })).toHaveCount(0);
  await viewer.getByRole("button", { name: "Packing" }).click();
  await expect(cell("Lamp")).toBeVisible();
  await expect(viewer.getByRole("columnheader", { name: "B" })).toBeVisible();
  await viewer.getByRole("button", { name: "Empty" }).click();
  await expect(viewer.getByText("This sheet is empty.")).toBeVisible();
  await checkScreen(page);
});

test("100,000 lines scroll like twenty", async ({ browser }) => {
  const { page } = await newPerson(browser);
  const lines = Array.from(
    { length: 100_000 },
    (_, at) => `${at + 1};Person ${at + 1};Oslo;${at},50`,
  );
  await putFiles(page, { "people.csv": ["Number;Name;Place;Cost", ...lines].join("\n") });
  await page.reload();
  await open(page, "people.csv");
  const viewer = viewerOf(page);
  const cell = (name: string) => viewer.getByRole("gridcell", { name, exact: true });
  await expect(cell("Person 1")).toBeVisible();

  const table = viewer.getByRole("grid");
  /** How long one picture took at most, while it goes through the whole table. */
  const slowest = await table.evaluate(async (box) => {
    let [before, most] = [performance.now(), 0];
    for (let at = 0; at <= 60; at++) {
      box.scrollTop = (box.scrollHeight * at) / 60;
      const now = await new Promise<number>((done) => requestAnimationFrame(done));
      most = Math.max(most, now - before);
      before = now;
    }
    return most;
  });
  expect(slowest).toBeLessThan(250);
  await expect(cell("Person 100000")).toBeVisible();
  expect(await viewer.getByRole("row").count()).toBeLessThan(120);

  await viewer.getByRole("button", { name: "Search in this file" }).click();
  await viewer.getByRole("searchbox").pressSequentially("person 777");
  await expect(viewer.getByRole("search").getByRole("status")).toHaveText("1 of 111");
  await expect(cell("Person 777")).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(viewer.getByRole("search").getByRole("status")).toHaveText("2 of 111");
  await expect(cell("Person 7770")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(viewer.getByRole("searchbox")).toHaveCount(0);
  await expect(cell("Person 7770")).toBeVisible();
});
