import { readFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
import { checkScreen, choose, detailsIn, newPerson, putFiles } from "./screens.ts";

test("a photo says when and where it was taken", async ({ browser }) => {
  const { page } = await newPerson(browser);
  const photo = Buffer.from(readFileSync("../server/helper/tests/files/place.jpg"));
  await putFiles(page, { "Kaaba.jpg": photo, "Nothing.jpg": "no photo" });
  await page.reload();
  const outside: string[] = [];
  page.on("request", (request) => {
    if (!request.url().startsWith(new URL(page.url()).origin)) outside.push(request.url());
  });
  await choose(page, "Kaaba.jpg", "Details");
  const details = detailsIn(page);
  await expect(details.getByText(/May.*2026, 0?7:08/)).toBeVisible();
  await expect(details.getByText("Google Pixel 9")).toBeVisible();
  await expect(details.getByText("ƒ/1.7 · 1/120 s · ISO 50 · 25 mm")).toBeVisible();
  await expect(details.getByText("40 × 60")).toBeVisible();
  const map = details.getByRole("link", { name: "Makkah, Saudi Arabia" });
  await expect(map).toHaveAttribute("href", /openstreetmap\.org.*21\.42250/);
  await expect(map.locator("path").first()).toHaveAttribute("d", /^M/);
  await checkScreen(page);
  expect(outside).toEqual([]); // nobody else learns where it was
});
