import { expect, test } from "@playwright/test";
import { checkScreen, expectTrouble } from "./screens.ts";

const start = { cookies: [], origins: [] };

test.describe("a browser in German", () => {
  test.use({ storageState: start, locale: "de-AT" });

  test("gets German, also when the server says no", async ({ page }) => {
    await page.goto("/login");
    await expect(page.getByRole("heading", { name: "Anmelden" })).toBeVisible();
    await page.getByLabel("E-Mail").fill("sam@example.com");
    await page.getByLabel("Passwort", { exact: true }).fill("not the password");
    await page.getByRole("button", { name: "Anmelden", exact: true }).click();
    await expectTrouble(page, "E-Mail oder Passwort ist falsch.");
  });
});

test.describe("a browser in a language that Raff does not have", () => {
  test.use({ storageState: start, locale: "is-IS" });

  test("gets English", async ({ page }) => {
    await page.goto("/login");
    await expect(page.getByRole("heading", { name: "Log in" })).toBeVisible();
  });
});

test("everybody can choose a language, and nothing is cut off in it", async ({ page }) => {
  await page.goto("/settings");
  await page.getByLabel("Language").selectOption("العربية");
  await expect(page.getByRole("heading", { name: "الإعدادات" })).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("dir", "rtl");
  await checkScreen(page);

  const all = (await page.locator("html").getAttribute("data-languages"))!.split(" ");
  for (const language of all) {
    await page.getByLabel(/./).and(page.locator("select")).selectOption(language);
    await expect(page.locator("html")).toHaveAttribute("lang", language);
    for (const path of ["/", "/trash", "/admin/server", "/settings"]) {
      await page.goto(path);
      await expect(page.locator("main .bone")).toHaveCount(0);
      const tooWide = await page.evaluate(() => {
        const { scrollWidth, clientWidth } = document.documentElement;
        return scrollWidth - clientWidth;
      });
      expect(tooWide, `${path} in ${language}`).toBeLessThanOrEqual(0);
    }
  }
});
