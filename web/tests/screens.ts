import AxeBuilder from "@axe-core/playwright";
import { createHmac } from "node:crypto";
import { test as base, type Browser, expect, type Locator, type Page } from "@playwright/test";
import { sam } from "../playwright.config.ts";

/** Closes every browser that a test opened. Otherwise all of them go on asking for news. */
export const test = base.extend<{ closesAll: void }>({
  closesAll: [
    async ({ browser }, use) => {
      await use();
      await Promise.all(browser.contexts().map((one) => one.close()));
    },
    { auto: true },
  ],
});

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
      const boxes = [all, ...document.querySelectorAll("dialog, dialog .overflow-y-auto")];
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

/** Presses one of the places. On a phone some of them are behind "More". */
export async function goTo(page: Page, name: string) {
  const places = page.getByRole("navigation", { name: "Places" });
  await places.waitFor();
  // The one to the storage also says how much is used.
  const link = places.getByRole("link", { name: new RegExp(`^${name}(:|$)`) });
  if (await link.isVisible()) return link.click();
  await places.getByRole("button", { name: "More" }).click();
  await pick(page, name, false);
}

/** One line of the open menu. Until the menu is gone, nothing else can be pressed. */
async function pick(page: Page, name: string, exact = true) {
  await page.getByRole("menuitem", { name, exact }).click();
  await expect(page.getByRole("menu")).toHaveCount(0);
}

/** The details of a file: beside a list or an open file, and where there is no room, over it. */
export const detailsIn = (page: Page) =>
  page
    .getByRole("complementary", { name: "Details" })
    .or(page.getByRole("dialog", { name: /^Details of/ }));

/** On the phone they have no button that can be seen. */
export async function closeDetails(page: Page) {
  const details = detailsIn(page);
  if (page.viewportSize()!.width < 640) await page.keyboard.press("Escape");
  else await details.getByRole("button", { name: "Close" }).click();
  await expect(details).toHaveCount(0);
}

/** Something went wrong, and the screen says so. */
export async function expectTrouble(page: Page, text: string) {
  await expect(page.getByRole("alert").filter({ hasText: text })).toBeVisible();
}

/**
 * Another tab is in front of this one, or not any more. The browser of the tests shows all tabs at
 * once, and what is seen asks for news every few seconds.
 */
export const setHidden = (page: Page, hidden: boolean) =>
  page.evaluate((isHidden) => {
    Object.defineProperties(document, {
      hidden: { value: isHidden, configurable: true },
      visibilityState: { value: isHidden ? "hidden" : "visible", configurable: true },
    });
    // Later, because the page may be gone right after it.
    setTimeout(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
  }, hidden);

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
  if (browser.browserType().name() !== "chromium") return page; // the others have no finger to lend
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
  const invite = () =>
    admin.request.post("/api/admin/people", { data: { name: "Ida", email, isAdmin } });
  let answer = await invite();
  if (answer.status() === 428) {
    // On a busy computer all tests take longer than the ten minutes that a password counts for.
    await admin.request.post("/api/confirm", { data: { password: person.password } });
    answer = await invite();
  }
  const { link } = await answer.json();
  const page = await newBrowser(browser);
  await page.goto(link);
  await page.getByLabel("New password").fill(person.password);
  await page.getByRole("button", { name: "Log in" }).click();
  await expect(page.getByRole("heading", { name: "My files" })).toBeVisible();
  return { page, email };
}

/** Puts files into a folder, or into "My files", without the website. */
export async function putFiles(
  page: Page,
  files: Record<string, string | Buffer<ArrayBuffer>>,
  at?: string,
) {
  const form = new FormData();
  const about = Object.keys(files).map((path) => ({ path, ifExists: "newVersion" }));
  form.append("files", JSON.stringify(about));
  for (const content of Object.values(files)) form.append("file", new Blob([content]), "file");
  const start = await (await page.request.get("/api/start")).json();
  const answer = await page.request.post(`/api/folders/${at ?? start.me.folder}/files`, {
    multipart: form,
  });
  expect(answer.ok(), await answer.text()).toBe(true);
}

/** Until the search finds what is written in all files of this person. */
export const areRead = (page: Page) =>
  expect
    .poll(async () => (await (await page.request.get("/api/search/inside?text=aa")).json()).unread)
    .toBe(0);

/** Picks files or one whole folder, like somebody with a mouse or a finger. */
export async function upload(
  page: Page,
  what: "Upload files" | "Upload folder",
  files: string | string[],
) {
  // The phone has one gold button for everything that can be added.
  await page.getByRole("button", { name: /^(Upload|Add)$/ }).click();
  const asked = page.waitForEvent("filechooser");
  await pick(page, what);
  // Tens of thousands of files take a while.
  await (await asked).setFiles(files, { timeout: 30_000 });
}

/** How much of it is done, from 0 to 100. */
export const progress = (page: Page) => async () => {
  const bar = page.getByRole("progressbar", { name: "Upload" });
  return Number(await bar.getAttribute("aria-valuenow"));
};

/** The line of a file or folder, in a list or as a tile. */
export const line = (page: Page, name: string) =>
  page.getByRole("row").filter({ has: page.getByRole("link", { name, exact: true }) });

/** Everything somebody can do with a file is behind the three dots. */
export async function choose(page: Page, name: string, what: string) {
  await line(page, name)
    .getByRole("button", { name: `More options for ${name}` })
    .click();
  await pick(page, what);
}

/** Chooses this one from the list behind the button `label`. */
export async function select(where: Page | Locator, label: string, name: string) {
  const page = "page" in where ? where.page() : where;
  await where.getByRole("button", { name: `${label}: ` }).click();
  await page.getByRole("menuitemradio", { name, exact: true }).click();
  await expect(page.getByRole("menu")).toHaveCount(0);
}

/** Shares this file or folder with somebody, or with a group. */
export async function share(page: Page, name: string, who: string, level?: string) {
  await choose(page, name, "Share");
  const dialog = page.getByRole("dialog");
  if (level) await select(dialog, "What they can do", level);
  await dialog.getByLabel("Add people or groups").fill(who);
  await dialog.getByRole("list", { name: "People and groups found" }).getByRole("button").click();
  await expect(dialog.getByLabel("Add people or groups")).toHaveValue("");
}

/** What an authenticator app shows. Written after RFC 6238. `later` counts half minutes. */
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
