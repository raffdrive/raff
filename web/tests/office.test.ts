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
