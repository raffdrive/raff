import AxeBuilder from "@axe-core/playwright";
import { createHmac } from "node:crypto";
import { type Browser, expect, type Page } from "@playwright/test";
import { sam } from "../playwright.config.ts";

/** Checks the open page in light, dark, right-to-left and with large letters: usable by everyone. */
export async function checkScreen(page: Page) {
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    const { violations } = await new AxeBuilder({ page }).analyze();
    expect(violations.map((v) => `${colorScheme}: ${v.help}: ${v.nodes[0]?.html}`)).toEqual([]);
  }
  for (const look of [{ dir: "rtl" }, { letters: "200%" }, {}]) {
    const tooWide = await page.evaluate(({ dir = "ltr", letters = "" }) => {
      const all = document.documentElement;
      all.dir = dir;
      all.style.fontSize = letters;
      const boxes = [all, ...document.querySelectorAll("dialog")];
      return Math.max(...boxes.map((box) => box.scrollWidth - box.clientWidth));
    }, look);
    expect(tooWide, `cut off at the side with ${JSON.stringify(look)}`).toBeLessThanOrEqual(0);
  }
}

export const person = {
  name: "Sam",
  email: "sam@example.com",
  password: "correct horse battery",
};

/** Something went wrong, and the screen says so. */
export async function expectTrouble(page: Page, text: string) {
  await expect(page.getByRole("alert").filter({ hasText: text })).toBeVisible();
}

/** Every test comes from its own address, so they do not slow each other down. */
const ownAddress = () => ({
  "x-forwarded-for": `198.18.${Math.floor(Math.random() * 256)}.${Math.floor(Math.random() * 256)}`,
});

export async function logIn(page: Page, { password = person.password, email = person.email } = {}) {
  await page.setExtraHTTPHeaders(ownAddress());
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Log in" }).click();
}

/** One more browser, where nobody is logged in yet. Its finger is always the right one. */
export async function newBrowser(browser: Browser) {
  const context = await browser.newContext({
    storageState: { cookies: [], origins: [] },
    extraHTTPHeaders: ownAddress(),
  });
  const page = await context.newPage();
  const chrome = await context.newCDPSession(page);
  await chrome.send("WebAuthn.enable");
  await chrome.send("WebAuthn.addVirtualAuthenticator", {
    options: {
      protocol: "ctap2",
      transport: "internal",
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
    },
  });
  return page;
}

/** Sam invites somebody new, who then has Raff open in a browser of their own. */
export async function newPerson(browser: Browser, { isAdmin = false } = {}) {
  const email = `ida-${crypto.randomUUID()}@example.com`;
  const admin = await browser.newContext({ storageState: sam });
  const answer = await admin.request.post("/api/admin/people", {
    data: { name: "Ida", email, isAdmin },
  });
  const { link } = await answer.json();
  const page = await newBrowser(browser);
  await page.goto(link);
  await page.getByLabel("New password").fill(person.password);
  await page.getByRole("button", { name: "Log in" }).click();
  await expect(page.getByRole("heading", { name: "My files" })).toBeVisible();
  return { page, email };
}

/** What an app for 6-digit codes shows. Written after RFC 6238. `later` counts half minutes. */
export function codeOf(secret: string, later = 0) {
  const letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
  const bits = [...secret].map((letter) => letters.indexOf(letter).toString(2).padStart(5, "0"));
  const bytes = bits.join("").match(/.{8}/g)!;
  const step = Buffer.alloc(8);
  step.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30_000) + later));
  const key = Buffer.from(bytes.map((byte) => Number.parseInt(byte, 2)));
  const hash = createHmac("sha1", key).update(step).digest();
  const number = hash.readUInt32BE(hash.at(-1)! & 15) & 0x7fffffff;
  return String(number % 1_000_000).padStart(6, "0");
}
