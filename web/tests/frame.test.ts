import { expect, test } from "@playwright/test";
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
