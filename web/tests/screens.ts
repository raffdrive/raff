import AxeBuilder from "@axe-core/playwright";
import { expect, type Page } from "@playwright/test";

/** Checks the open page in light, dark and right-to-left: readable, usable by everyone, nothing cut off. */
export async function checkScreen(page: Page) {
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    const { violations } = await new AxeBuilder({ page }).analyze();
    expect(violations.map((v) => `${colorScheme}: ${v.help}: ${v.nodes[0]?.html}`)).toEqual([]);
  }
  for (const dir of ["rtl", "ltr"]) {
    const tooWide = await page.evaluate((value) => {
      document.documentElement.dir = value;
      return document.documentElement.scrollWidth - window.innerWidth;
    }, dir);
    expect(tooWide, `${dir}: the page scrolls sideways`).toBeLessThanOrEqual(0);
  }
}
