import { readFileSync } from "node:fs";
import { expect, type Page } from "@playwright/test";
import { checkScreen, choose, line, newBrowser, newPerson, putFiles, test } from "./screens.ts";

const sample = (name: string) =>
  readFileSync(new URL(`../../server/helper/tests/files/${name}`, import.meta.url));

const viewerOf = (page: Page) => page.getByRole("dialog").first();
const open = async (page: Page, name: string) => line(page, name).getByRole("link").click();

test("a letter and slides open like a PDF", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "trip.docx": sample("trip.docx"), "trip.pptx": sample("trip.pptx") });
  await page.reload();
  await open(page, "trip.docx");
  const viewer = viewerOf(page);
  const words = (text: string) => viewer.locator(".textLayer").getByText(text).first();
  await expect(words("Summer trip")).toBeVisible();
  // A document can hold a link that runs a program. This one does.
  await expect(viewer.locator(".annotationLayer, .textLayer").first()).toBeAttached();
  await expect(viewer.locator('a[href^="javascript:"]')).toHaveCount(0);
  await checkScreen(page);
  await page.goBack();
  await open(page, "trip.pptx");
  await expect(words("Friday at nine")).toBeVisible();
});

test("LibreOffice and RTF open like a PDF too", async ({ browser }) => {
  const { page } = await newPerson(browser);
  const names = ["trip.odp", "trip.odt", "trip.rtf"];
  await putFiles(page, Object.fromEntries(names.map((name) => [name, sample(name)])));
  await page.reload();
  for (const name of names) {
    await open(page, name);
    await expect(
      viewerOf(page).locator(".textLayer").getByText("Summer trip").first(),
    ).toBeVisible();
    await page.goBack();
  }
});

test("a letter and a table with a password", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    "letter.docx": sample("locked/locked.docx"),
    "table.ods": sample("locked/locked.ods"),
  });
  await page.reload();
  const viewer = viewerOf(page);
  const field = viewer.getByLabel("Password", { exact: true });
  for (const [name, seen] of [
    ["letter.docx", viewer.locator(".textLayer").getByText("Summer trip").first()],
    ["table.ods", viewer.getByRole("gridcell").first()],
  ] as const) {
    await open(page, name);
    await expect(field).toBeFocused();
    await checkScreen(page);
    await field.fill("open");
    await page.keyboard.press("Enter");
    await expect(viewer.getByRole("alert")).toHaveText("This password is wrong.");
    await field.fill("öffne مرحبا");
    await page.keyboard.press("Enter");
    await expect(seen).toBeVisible();
    await expect(field).toHaveCount(0);
    await page.goBack();
  }
  // Nothing of it is left for the next one at this browser.
  await open(page, "table.ods");
  await field.fill("open");
  await page.keyboard.press("Enter");
  await expect(viewer.getByRole("alert")).toHaveText("This password is wrong.");
});

test("what only looks like a letter can be downloaded", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "broken.docx": Buffer.from("PK\u0003\u0004 and nothing") });
  await page.reload();
  await open(page, "broken.docx");
  await expect(viewerOf(page).getByRole("button", { name: "Download" }).last()).toBeVisible();
  await checkScreen(page);
});

test("everybody with the link sees the letter", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "trip.docx": sample("trip.docx") });
  await page.reload();
  await choose(page, "trip.docx", "Share");
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "Create a link" }).click();
  const address = await dialog.getByLabel("Public link", { exact: true }).textContent();
  const visitor = await newBrowser(browser);
  await visitor.goto(address!.trim());
  await expect(visitor.locator(".textLayer").getByText("Summer trip").first()).toBeVisible();
});
