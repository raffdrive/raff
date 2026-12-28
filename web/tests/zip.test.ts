import { readFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
import { checkScreen, choose, line, newBrowser, newPerson, putFiles } from "./screens.ts";

const trip = Buffer.from(readFileSync("tests/files/trip.zip"));

test("a zip opens like a folder, and can become one", async ({ browser, isMobile }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Trip.zip": trip });
  await page.reload();
  const zip = line(page, "Trip.zip");
  await expect(zip).toBeVisible();
  await (isMobile ? zip.tap() : zip.dblclick());
  await expect(page.getByRole("heading", { name: "Trip.zip" })).toBeVisible();
  await line(page, "Trip").getByRole("link").click();
  await expect(line(page, "List.txt")).toContainText("1 kB");
  await expect(page.getByRole("row")).toHaveCount(4);
  await checkScreen(page);

  // One file of it opens like any other, and the arrows lead to the next one.
  await line(page, "Day 1").getByRole("link").click();
  await line(page, "Boat.svg").getByRole("link").click();
  const viewer = page.getByRole("dialog");
  await expect(viewer.getByRole("img", { name: "Boat.svg" })).toBeVisible();
  await page.keyboard.press("ArrowRight");
  await expect(viewer).toContainText("The sea was calm");
  await page.goBack();
  await expect(viewer).toHaveCount(0);

  // The way back goes folder by folder, and one file comes out as it is.
  await page.goBack();
  await expect(line(page, "List.txt")).toBeVisible();
  const [file] = await Promise.all([
    page.waitForEvent("download"),
    choose(page, "List.txt", "Download"),
  ]);
  expect(readFileSync(await file.path(), "utf8")).toBe("Bread, water, a map");
  const [some] = await Promise.all([
    page.waitForEvent("download"),
    choose(page, "Day 1", "Download"),
  ]);
  expect(some.suggestedFilename()).toBe("Day 1.zip");

  await page.getByRole("button", { name: "Unpack here" }).click();
  await page.getByRole("button", { name: "Open", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Trip", exact: true })).toBeVisible();
  await expect(page.getByRole("row")).toHaveCount(4);
  await expect(line(page, "Day 2")).toBeVisible();
});

test("a zip behind a public link", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Trip.zip": trip });
  await page.reload();
  await choose(page, "Trip.zip", "Share");
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "Create a link" }).click();
  const link = (await dialog.getByLabel("Public link", { exact: true }).textContent())!.trim();

  const visitor = await newBrowser(browser);
  await visitor.goto(link);
  await visitor.getByRole("button", { name: "Open", exact: true }).click();
  await line(visitor, "Trip").getByRole("link").click();
  await checkScreen(visitor);
  await line(visitor, "List.txt").getByRole("link").click();
  await expect(visitor.getByRole("dialog")).toContainText("Bread, water, a map");
  await expect(visitor.getByRole("button", { name: "Unpack here" })).toHaveCount(0);
});
