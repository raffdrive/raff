import { type Browser, expect, type Page } from "@playwright/test";
import { checkScreen, choose, detailsIn, line, newPerson, putFiles, test } from "./screens.ts";

/** The details of a file stand at the end of the screen, wherever somebody asks for them. */
const panelOf = (page: Page) => page.getByRole("complementary", { name: "Details" });
const nextTo = { position: { x: 400, y: 20 } };

async function withFiles(browser: Browser) {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Budget.txt": "twelve", "Notes.txt": "three", "Plan.txt": "one, two" });
  await page.goto("/");
  await expect(page.getByRole("row")).toHaveCount(3);
  return page;
}

test("from a menu they open beside the list", async ({ browser, isMobile }) => {
  test.skip(isMobile, "there they come from below");
  const page = await withFiles(browser);
  const panel = panelOf(page);
  const widthOf = async () => (await page.getByRole("grid").boundingBox())!.width;
  const wide = await widthOf();

  // Nothing moves under an open menu, and nothing comes that nobody asked for.
  await line(page, "Budget.txt").click({ button: "right", ...nextTo });
  await page.waitForTimeout(600);
  expect(await widthOf()).toBe(wide);
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await expect(panel).toHaveCount(0);

  await line(page, "Budget.txt").click({ button: "right", ...nextTo });
  await page.getByRole("menuitem", { name: "Details" }).click();
  await expect(panel.getByRole("heading", { name: "Budget.txt" })).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(panel, "the keyboard is there").toBeFocused();
  await checkScreen(page);

  // It is there already, and shows another one.
  await choose(page, "Plan.txt", "Details");
  await expect(panel.getByRole("heading", { name: "Plan.txt" })).toBeVisible();
  await expect(line(page, "Plan.txt")).toHaveAttribute("aria-selected", "true");
  await panel.getByRole("button", { name: "Close" }).click();
  await expect(panel).toHaveCount(0);
  await expect(page.getByRole("row", { selected: true })).toHaveCount(0);
  expect(await widthOf()).toBe(wide);
});

test("quick access has them in the same place", async ({ browser, isMobile }) => {
  test.skip(isMobile, "there they come from below");
  const page = await withFiles(browser);
  const panel = panelOf(page);
  await line(page, "Budget.txt").dblclick(nextTo);
  await expect(page.getByRole("dialog", { name: "Budget.txt" })).toBeVisible();
  await page.keyboard.press("Escape");
  const quick = page.getByRole("region", { name: "Quick access" }).getByRole("link");
  const ask = async () => {
    await quick.first().click({ button: "right" });
    await page.getByRole("menuitem", { name: "Details" }).click();
    await expect(panel.getByRole("heading", { name: "Budget.txt" })).toBeVisible();
    await expect(page.getByRole("dialog")).toHaveCount(0);
  };
  await ask();
  await expect(panel.getByText("My files")).toBeVisible();
  // What is selected in the list is of more interest now, and does not leave the other one behind.
  await line(page, "Notes.txt").click(nextTo);
  await expect(panel.getByRole("heading", { name: "Notes.txt" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(panel).toHaveCount(0);
  await ask();
  await page.keyboard.press("Escape");
  await expect(panel).toHaveCount(0);
  await ask();
  await page.mouse.click(500, 700);
  await expect(panel).toHaveCount(0);
});

test("they say where a file is, and lead there", async ({ browser, isMobile }) => {
  const page = await withFiles(browser);
  await putFiles(page, { "Trips/Rome/Tickets.txt": "two" });
  await page.reload();
  const details = detailsIn(page);
  const place = (name: string) => details.getByRole("link", { name, exact: true });

  // In its own folder too. On a phone they lie over the list, and the way there is free.
  await page.getByRole("link", { name: "Trips" }).first().click();
  await choose(page, "Rome", "Details");
  await place("Trips").click();
  if (isMobile) await expect(details).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Trips", level: 1 })).toBeVisible();

  await page.getByRole("link", { name: "Rome" }).first().click();
  await page.getByRole("link", { name: "Tickets.txt" }).first().click();
  await expect(page.getByRole("dialog", { name: "Tickets.txt" })).toBeVisible();

  // From a list of files that are in many folders, and while the file is open.
  await page.goto("/recent");
  await choose(page, "Tickets.txt", "Details");
  await expect(place("Rome")).toBeVisible();
  await page.reload();
  await page.getByRole("link", { name: "Tickets.txt" }).first().click();
  const file = page.getByRole("dialog", { name: "Tickets.txt", exact: true });
  await file.getByRole("button", { name: /^More options/ }).click();
  await page.getByRole("menuitem", { name: "Details" }).click();
  await checkScreen(page);
  await place("Rome").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Rome", level: 1 })).toBeVisible();
  await expect(line(page, "Tickets.txt")).toBeVisible();
});

test("beside an open file they stay while somebody goes on", async ({ browser, isMobile }) => {
  test.skip(isMobile, "there they come from below");
  const page = await withFiles(browser);
  await line(page, "Budget.txt").dblclick(nextTo);
  const file = page.getByRole("dialog");
  const panel = file.getByRole("complementary", { name: "Details" });
  await file.getByRole("button", { name: /^More options/ }).click();
  await page.getByRole("menuitem", { name: "Details" }).click();
  await expect(panel.getByRole("heading", { name: "Budget.txt" })).toBeVisible();
  await expect(file).toHaveCount(1);
  await expect(panel.getByText("1 version")).toBeVisible();
  await expect(panel.getByText("Only you")).toBeVisible();
  const text = (await file.getByText("twelve").boundingBox())!;
  expect(text.x + text.width).toBeLessThanOrEqual((await panel.boundingBox())!.x);
  await checkScreen(page);
  await page.keyboard.press("ArrowRight");
  await expect(panel.getByRole("heading", { name: "Notes.txt" })).toBeVisible();
  await panel.getByRole("button", { name: "Close" }).click();
  await expect(panel).toHaveCount(0);
  await expect(file.getByText("three"), "the file stays").toBeVisible();

  await file.getByRole("button", { name: /^More options/ }).click();
  await page.getByRole("menuitem", { name: "Details" }).click();
  await expect(panel).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(panel, "first only they go away").toHaveCount(0);
  await expect(file).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(file).toHaveCount(0);
});

test("without room beside the list they lie over it", async ({ browser, isMobile }) => {
  test.skip(isMobile, "there they come from below");
  const page = await withFiles(browser);
  await page.setViewportSize({ width: 800, height: 700 });
  const over = page.getByRole("dialog", { name: "Details of Budget.txt" });
  await choose(page, "Budget.txt", "Details");
  const box = over.getByRole("heading", { name: "Budget.txt", exact: true });
  await expect(box).toBeVisible();
  expect((await box.boundingBox())!.x, "at the end of the screen").toBeGreaterThan(420);
  await checkScreen(page);
  await over.getByRole("button", { name: "Close" }).click();
  await expect(over).toHaveCount(0);
  await line(page, "Plan.txt").dblclick(nextTo);
  await page
    .getByRole("dialog")
    .getByRole("button", { name: /^More options/ })
    .click();
  await page.getByRole("menuitem", { name: "Details" }).click();
  await expect(page.getByRole("dialog", { name: "Details of Plan.txt" })).toBeVisible();
  await page.mouse.click(100, 400);
  await expect(page.getByRole("dialog", { name: "Details of Plan.txt" })).toHaveCount(0);
  await expect(page.getByRole("dialog", { name: "Plan.txt" }), "the file stays").toBeVisible();
});

test("what happened to a file and to a folder", async ({ browser }) => {
  const page = await withFiles(browser);
  await choose(page, "Budget.txt", "Rename");
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Name").fill("Money.txt");
  await dialog.getByRole("button", { name: "Rename" }).click();
  await choose(page, "Money.txt", "Share");
  await dialog.getByRole("button", { name: "Create a link" }).click();
  await expect(dialog.getByText("Not yet")).toBeVisible();
  await dialog.getByRole("button", { name: "Done" }).click();

  await choose(page, "Money.txt", "Details");
  const details = detailsIn(page);
  await details.getByText("Activity").click();
  const lines = details.getByRole("listitem");
  await expect(lines).toHaveCount(3);
  await expect(lines.nth(0)).toContainText("Public link created");
  await expect(lines.nth(1)).toContainText("Renamed from Budget.txt to Money.txt");
  await expect(lines.nth(2)).toContainText("Added");
  await checkScreen(page);
  await details.getByRole("button", { name: "Close" }).click();
  await choose(page, "Money.txt", "Move to bin");
  await expect(line(page, "Money.txt")).toHaveCount(0);

  // A folder knows it of everything in it, and what belongs together is one line.
  await putFiles(page, { "Taxes/One.txt": "1", "Taxes/Two.txt": "2" });
  await choose(page, "Taxes", "Details");
  await details.getByText("Activity").click();
  await expect(lines.first()).toContainText(/Added\s*(One.txt and Two.txt|Two.txt and One.txt)/);
});
