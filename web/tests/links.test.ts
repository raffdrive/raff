import { readFileSync } from "node:fs";
import { expect, type Page } from "@playwright/test";
import {
  checkScreen,
  choose,
  closeDetails,
  detailsIn,
  goTo,
  line,
  newBrowser,
  newPerson,
  putFiles,
  test,
} from "./screens.ts";

const dialogOf = (page: Page) => page.getByRole("dialog");
const sample = (name: string) => Buffer.from(readFileSync(`../server/helper/tests/files/${name}`));
const trip = Buffer.from(readFileSync("tests/files/trip.zip"));

test("a public link to a folder, with a password and an end", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Photos/Sea.txt": "blue", "Photos/Day 1/Boat.txt": "white" });
  await page.reload();
  await choose(page, "Photos", "Share");
  const dialog = dialogOf(page);
  await dialog.getByRole("button", { name: "Create a link" }).click();
  const link = (await dialog.getByLabel("Public link", { exact: true }).textContent())!.trim();
  await checkScreen(page);

  const visitor = await newBrowser(browser);
  await visitor.goto(link);
  await expect(visitor.getByRole("heading", { name: "Photos" })).toBeVisible();
  await checkScreen(visitor);
  await line(visitor, "Day 1").getByRole("link").click();
  await expect(line(visitor, "Boat.txt")).toBeVisible();
  await visitor.goBack();
  await line(visitor, "Sea.txt").getByRole("link").click();
  await expect(dialogOf(visitor).getByText("blue")).toBeVisible();
  await visitor.keyboard.press("Escape");
  await line(visitor, "Sea.txt")
    .getByRole("button", { name: /^More options/ })
    .click();
  await expect(visitor.getByRole("menuitem", { name: "Download" })).toBeVisible();
  await expect(visitor.getByRole("menuitem", { name: "Move to bin" })).toHaveCount(0);
  await visitor.keyboard.press("Escape");
  const download = visitor.waitForEvent("download");
  await visitor.getByRole("button", { name: "Download all" }).click();
  expect((await download).suggestedFilename()).toBe("Photos.zip");

  await dialog.getByRole("button", { name: "Set up: Password" }).click();
  await dialog.getByLabel("Password", { exact: true }).fill("olive tree");
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog.getByRole("button", { name: "Change: Password" })).toBeVisible();
  await dialog.getByRole("button", { name: "Choose: Expires" }).click();
  await expect(dialog.getByRole("button", { name: "Save" })).toBeDisabled();
  await expect(dialog.getByRole("button", { name: "Next month" })).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Save" })).toBeInViewport({ ratio: 1 });
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Next month" }).click();
  await dialog.getByRole("button", { name: / 15, / }).click();
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog.getByText(/^\w+ 15, \d{4}$/)).toBeVisible();

  await visitor.reload();
  await expect(visitor.getByText("This link has a password")).toBeVisible();
  await checkScreen(visitor);
  await visitor.getByLabel("Password", { exact: true }).fill("wrong one");
  await visitor.getByRole("button", { name: "Open" }).click();
  await expect(visitor.getByRole("alert").filter({ hasText: /password/i })).toBeVisible();
  await visitor.getByLabel("Password", { exact: true }).fill("olive tree");
  await visitor.getByRole("button", { name: "Open" }).click();
  await expect(line(visitor, "Sea.txt")).toBeVisible();

  await dialog.getByRole("button", { name: "Remove link" }).click();
  const sure = page.getByRole("dialog", { name: "Remove the public link?" });
  await checkScreen(page);
  await sure.getByRole("button", { name: "Remove link" }).click();
  await expect(dialog.getByRole("button", { name: "Create a link" })).toBeVisible();
  await visitor.reload();
  await expect(visitor.getByText("This link does not work")).toBeVisible();
  await checkScreen(visitor);
});

test("a public link to one file, and the list of all links", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Letter.txt": "Dear all" });
  await page.reload();
  await choose(page, "Letter.txt", "Share");
  await dialogOf(page).getByRole("button", { name: "Create a link" }).click();
  await dialogOf(page).getByRole("button", { name: "Set up: Password" }).click();
  await dialogOf(page).getByLabel("Password", { exact: true }).fill("olive tree");
  await dialogOf(page).getByRole("button", { name: "Save" }).click();
  await expect(dialogOf(page).getByRole("button", { name: "Remove: Password" })).toBeVisible();
  // This answer comes late, and must not close what was opened since.
  const late = Promise.withResolvers<void>();
  await page.route("**/link", async (route) => {
    if (route.request().method() === "PUT") await late.promise;
    await route.continue();
  });
  await dialogOf(page).getByRole("button", { name: "Remove: Password" }).click();
  await dialogOf(page).getByRole("button", { name: "Choose: Expires" }).click();
  const save = dialogOf(page).getByRole("button", { name: "Save" });
  await expect(save).toHaveAttribute("aria-busy", "true");
  late.resolve();
  await expect(save).toHaveAttribute("aria-busy", "false");
  await dialogOf(page).getByRole("button", { name: "Next month" }).click();
  await dialogOf(page).getByRole("button", { name: / 15, / }).click();
  await save.click();
  const shown = dialogOf(page).getByLabel("Public link", { exact: true });
  const link = (await shown.textContent())!.trim();
  await dialogOf(page).getByRole("button", { name: "Close" }).click();
  await goTo(page, "Links");
  await expect(line(page, "Letter.txt")).toContainText(/Until \w+ 15/);
  await checkScreen(page);
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
  await choose(page, "Letter.txt", "Copy link");
  await expect(page.getByText("Link copied")).toBeVisible();
  const copied = () => page.evaluate(() => navigator.clipboard.readText());
  expect(await copied()).toBe(link);
  await page.evaluate(() => navigator.clipboard.writeText(""));
  await choose(page, "Letter.txt", "Details");
  await detailsIn(page).getByRole("button", { name: "Copy link" }).click();
  await expect.poll(copied).toBe(link);
  await closeDetails(page);

  const visitor = await newBrowser(browser);
  await visitor.goto(link);
  await expect(dialogOf(visitor).getByText("Dear all")).toBeVisible();
  await expect(visitor).toHaveURL(link);
  const details = detailsIn(visitor);
  await dialogOf(visitor)
    .getByRole("button", { name: /^More options/ })
    .click();
  await visitor.getByRole("menuitem", { name: "Details" }).click();
  await expect(details.getByText("1 kB")).toBeVisible();
  await checkScreen(visitor);
  await closeDetails(visitor);
  await visitor.keyboard.press("Escape");
  await expect(visitor.getByRole("heading", { name: "Letter.txt" })).toBeVisible();
  await checkScreen(visitor);
  await visitor.getByRole("button", { name: "Open", exact: true }).click();
  await expect(dialogOf(visitor).getByText("Dear all")).toBeVisible();
  await visitor.goBack();
  await expect(dialogOf(visitor)).toHaveCount(0);
  await expect(visitor).toHaveURL(link);
  await visitor.goto(link.replace(/#.*/, ""));
  await expect(visitor.getByText("This link does not work")).toBeVisible();
});

test("the address for public links has all that a visitor needs, and nothing else", async ({
  browser,
}) => {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    "Trip/1.jpg": sample("place.jpg"),
    "Trip/2.pdf": sample("letter.pdf"),
    "Trip/3.docx": sample("trip.docx"),
    "Trip/4.xls": sample("old.xls"),
    "Trip/5.txt": "Dear all",
    "Trip/6.zip": trip,
  });
  await page.reload();
  await choose(page, "Trip", "Share");
  await dialogOf(page).getByRole("button", { name: "Create a link" }).click();
  const shown = dialogOf(page).getByLabel("Public link", { exact: true });
  const link = (await shown.textContent())!.trim();
  expect(link).toMatch(/^http:\/\/share\.example\.com\/s#/);

  const visitor = await newBrowser(browser);
  const missing = new Set<string>();
  visitor.on("response", (answer) => {
    if (answer.status() >= 400) missing.add(new URL(answer.url()).pathname);
  });
  await visitor.goto(link);
  await line(visitor, "1.jpg").getByRole("link").click();
  const open = dialogOf(visitor);
  await expect(open.getByRole("img", { name: "1.jpg" })).toHaveJSProperty("complete", true);
  for (const words of ["lighthouse", "Summer trip", "date", "Dear all"]) {
    await visitor.keyboard.press("ArrowRight");
    await expect(open.getByText(words).first()).toBeVisible();
  }
  await visitor.keyboard.press("Escape");
  await line(visitor, "6.zip").getByRole("link").click();
  await expect(line(visitor, "Trip")).toBeVisible();
  // Every page asks for it ahead, see app.html. A visitor needs no answer.
  missing.delete("/api/start");
  expect([...missing]).toEqual([]);

  const home = await visitor.goto("http://share.example.com/");
  expect(home!.status()).toBe(404);
  // Where all of Raff is, the same link works too.
  await visitor.goto(new URL(link).pathname + new URL(link).hash);
  await expect(line(visitor, "1.jpg")).toBeVisible();
});

test("another link in the same tab", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Letter.txt": "Dear all", "Trip.zip": trip });
  const { me } = await (await page.request.get("/api/start")).json();
  const { items } = await (await page.request.get(`/api/folders/${me.folder}`)).json();
  const [letter, zip] = await Promise.all(
    items.map(async ({ id }: { id: string }) => {
      const answer = await page.request.put(`/api/items/${id}/link`, { data: {} });
      return (await answer.json()).address;
    }),
  );

  const visitor = await newBrowser(browser);
  await visitor.goto(letter);
  await expect(dialogOf(visitor).getByText("Dear all")).toBeVisible();
  // Only what comes after the # is another one, so the browser itself opens nothing.
  await visitor.evaluate((link) => void (location.href = link), zip);
  await expect(visitor.getByRole("heading", { name: "Trip.zip" })).toBeVisible();
  await expect(dialogOf(visitor)).toHaveCount(0);
  await visitor.goBack();
  await expect(dialogOf(visitor).getByText("Dear all")).toBeVisible();
});
