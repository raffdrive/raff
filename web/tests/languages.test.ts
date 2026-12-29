import { expect } from "@playwright/test";
import { checkScreen, expectTrouble, select, test } from "./screens.ts";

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
  await select(page, "Language", "العربية");
  await expect(page.getByRole("heading", { name: "الإعدادات" })).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("dir", "rtl");
  await checkScreen(page);

  const all = (await page.locator("html").getAttribute("data-languages"))!.split(" ");
  for (const language of all) {
    const name = new Intl.DisplayNames(language, { type: "language" }).of(language)!;
    await page.locator("main button[aria-haspopup=menu]").click();
    await page.getByRole("menuitemradio", { name: new RegExp(`^${name}$`, "i") }).click();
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

test("a list to choose from works with the keyboard", async ({ page }) => {
  await page.goto("/settings");
  const button = page.getByRole("button", { name: "Language: " });
  await button.press("Enter");
  await expect(page.getByRole("menuitemradio", { name: "System" })).toBeFocused();
  await checkScreen(page);
  await page.keyboard.press("e");
  await expect(page.getByRole("menuitemradio", { name: "English" })).toBeFocused();
  await page.keyboard.press("e");
  await expect(page.getByRole("menuitemradio", { name: "Español" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect(button).toBeFocused();
});

test("a hint shows up under the mouse", async ({ page, isMobile }) => {
  test.skip(isMobile, "a finger has no hints");
  await page.goto("/");
  const slim = page.getByRole("button", { name: /sidebar/ });
  await slim.hover();
  const hint = page.locator("[popover]");
  await expect(hint).toBeVisible();
  await expect(hint).toHaveText(/sidebar/);
  await page.mouse.move(400, 500);
  await expect(hint).toBeHidden();
  await expect(slim).toHaveAttribute("title", /sidebar/);
});
