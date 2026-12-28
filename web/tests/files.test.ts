import { readFileSync } from "node:fs";
import { type Browser, expect, type Locator, test } from "@playwright/test";
import {
  areRead,
  checkScreen,
  choose,
  detailsIn,
  goTo,
  line,
  newPerson,
  putFiles,
} from "./screens.ts";

/** Somebody new, with a few files and a folder. */
async function withFiles(browser: Browser) {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    "Photos/Sea.txt": "blue",
    "Budget.txt": "twelve",
    "Notes.md": "# Notes",
    "Plan.txt": "one, two",
  });
  await page.goto("/");
  await expect(page.getByRole("row")).toHaveCount(4);
  return page;
}

test("rename, star, delete and bring back", async ({ browser }) => {
  const page = await withFiles(browser);
  const dialog = page.getByRole("dialog");
  await checkScreen(page);

  await choose(page, "Budget.txt", "Rename");
  await checkScreen(page);
  await dialog.getByLabel("Name").fill("Money.txt");
  await dialog.getByRole("button", { name: "Rename" }).click();
  await expect(line(page, "Money.txt")).toBeVisible();
  await expect(line(page, "Budget.txt")).toHaveCount(0);

  await choose(page, "Money.txt", "Rename");
  await dialog.getByLabel("Name").fill("Plan.txt");
  await dialog.getByRole("button", { name: "Rename" }).click();
  await expect(dialog.getByRole("alert").filter({ hasText: /./ }), "taken").toBeVisible();
  await expect(dialog.getByLabel("Name"), "nobody types it twice").toHaveValue("Plan.txt");
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(line(page, "Money.txt"), "it has its old name again").toBeVisible();

  await choose(page, "Money.txt", "Add to starred");
  await goTo(page, "Starred");
  await expect(page.getByRole("row")).toHaveCount(1);
  await checkScreen(page);
  await choose(page, "Money.txt", "Remove from starred");
  await expect(page.getByText("Nothing starred yet")).toBeVisible();

  await goTo(page, "Files");
  await choose(page, "Money.txt", "Move to bin");
  await expect(line(page, "Money.txt")).toHaveCount(0);
  await checkScreen(page);
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(line(page, "Money.txt")).toBeVisible();

  await choose(page, "Photos", "Move to bin");
  await expect(line(page, "Photos")).toHaveCount(0);
  await goTo(page, "Bin");
  await expect(page.getByText("Photos", { exact: true })).toBeVisible();
  await checkScreen(page);
  await page.getByRole("button", { name: "More options for Photos" }).click();
  await page.getByRole("menuitem", { name: "Restore" }).click();
  await expect(page.getByText("The bin is empty")).toBeVisible();
  await goTo(page, "Files");
  await line(page, "Photos").getByRole("link").click();
  await expect(line(page, "Sea.txt")).toBeVisible();
  await page.reload();
  await expect(line(page, "Sea.txt")).toBeVisible();
});

test("the bin is emptied for good", async ({ browser }) => {
  const page = await withFiles(browser);
  for (const name of ["Budget.txt", "Notes.md", "Plan.txt"]) {
    await choose(page, name, "Move to bin");
    await expect(line(page, name)).toHaveCount(0);
  }
  await goTo(page, "Bin");
  await page.getByRole("button", { name: "More options for Notes.md" }).click();
  await page.getByRole("menuitem", { name: "Delete forever" }).click();
  const dialog = page.getByRole("dialog");
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Delete forever" }).click();
  await expect(page.getByRole("row").filter({ hasText: "Notes.md" })).toHaveCount(0);
  await page.getByRole("button", { name: "Empty bin" }).click();
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByRole("row").filter({ hasText: "Plan.txt" })).toBeVisible();
  await page.getByRole("button", { name: "Empty bin" }).click();
  await dialog.getByRole("button", { name: "Empty bin" }).click();
  await expect(page.getByText("The bin is empty")).toBeVisible();
  await page.reload();
  await expect(page.getByText("The bin is empty")).toBeVisible();
});

test("several things in the bin at once", async ({ browser, isMobile }) => {
  const page = await withFiles(browser);
  for (const name of ["Budget.txt", "Notes.md", "Photos", "Plan.txt"]) {
    await choose(page, name, "Move to bin");
    await expect(line(page, name)).toHaveCount(0);
  }
  await goTo(page, "Bin");
  const deleted = (name: string) => page.getByRole("row").filter({ hasText: name });
  await expect(page.getByRole("row").first(), "the last one first").toContainText("Plan.txt");
  await deleted("Plan.txt").getByRole("checkbox").click();
  await deleted("Photos").getByRole("checkbox").click();
  await expect(page.getByRole("status").filter({ hasText: "2 selected" })).toBeVisible();
  await checkScreen(page);
  await page.getByRole("button", { name: "Restore" }).click();
  await expect(page.getByRole("row")).toHaveCount(2);
  await expect(page.getByText("2 are back in their folders")).toBeVisible();

  if (!isMobile) {
    await page.getByRole("grid").focus();
    await page.keyboard.press("Control+a");
    await page.keyboard.press("Delete");
  } else {
    for (const name of ["Budget.txt", "Notes.md"])
      await deleted(name).getByRole("checkbox").click();
    await page.getByRole("button", { name: "Delete forever" }).click();
  }
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("Delete 2 files and folders forever?");
  await dialog.getByRole("button", { name: "Delete forever" }).click();
  await expect(page.getByText("The bin is empty")).toBeVisible();
  await goTo(page, "Files");
  await expect(page.getByRole("row")).toHaveCount(2);
});

test("move into a new folder, and back", async ({ browser }) => {
  const page = await withFiles(browser);
  const dialog = page.getByRole("dialog");
  await choose(page, "Plan.txt", "Move");
  await expect(dialog.getByRole("button", { name: "Photos" })).toBeVisible();
  await checkScreen(page);
  await dialog.getByRole("button", { name: "New folder" }).click();
  await dialog.getByLabel("Name").fill("Work");
  await dialog.getByRole("button", { name: "Create" }).click();
  await dialog.getByRole("button", { name: "Move here" }).click();
  await expect(line(page, "Plan.txt")).toHaveCount(0);
  await line(page, "Work").getByRole("link").click();
  await expect(line(page, "Plan.txt")).toBeVisible();
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(page.getByText("This folder is empty")).toBeVisible();
  await checkScreen(page);
  await page.goBack();
  await expect(line(page, "Plan.txt")).toBeVisible();
});

test("copy beside itself and into a folder", async ({ browser }) => {
  const page = await withFiles(browser);
  const dialog = page.getByRole("dialog");
  await choose(page, "Plan.txt", "Copy");
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Copy here" }).click();
  await expect(line(page, "Plan (2).txt")).toBeVisible();
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(line(page, "Plan (2).txt")).toHaveCount(0);
  await expect(line(page, "Plan.txt")).toBeVisible();

  await choose(page, "Plan.txt", "Copy");
  await dialog.getByRole("button", { name: "Photos" }).click();
  await dialog.getByRole("button", { name: "Copy here" }).click();
  await expect(page.getByText("Plan.txt copied to Photos")).toBeVisible();
  await line(page, "Photos").getByRole("link").click();
  await expect(line(page, "Plan.txt")).toBeVisible();
});

test("everything with the keyboard", async ({ browser, isMobile }) => {
  test.skip(isMobile, "a phone has no keys");
  const page = await withFiles(browser);
  const keys = page.keyboard;
  const dialog = page.getByRole("dialog");
  await keys.press("Shift+F");
  await dialog.getByLabel("Name").fill("Copies");
  await keys.press("Enter");
  await expect(line(page, "Copies")).toBeVisible();
  await keys.press("?");
  await expect(dialog.getByText("Keyboard shortcuts")).toBeVisible();
  await checkScreen(page);
  await keys.press("Escape");
  await expect(dialog).toHaveCount(0);

  // Two files, copied and then moved into the new folder.
  await page.getByRole("grid").focus();
  await keys.type("bud");
  await keys.press("Shift+ArrowDown");
  await expect(line(page, "Notes.md")).toHaveAttribute("aria-selected", "true");
  await keys.press("Control+c");
  await expect(page.getByText(/2 copied\. Paste them with/)).toBeVisible();
  await line(page, "Copies").getByRole("link").click();
  await expect(page.getByText("This folder is empty")).toBeVisible();
  await keys.press("Control+v");
  await expect(page.getByRole("row")).toHaveCount(2);
  // The names are in the clipboard of the computer. Whoever copies something else means that.
  await keys.press("/");
  await keys.press("Control+v");
  const field = page.getByRole("searchbox", { name: "Search files" });
  await expect(field).toHaveValue(/Budget\.txt.*Notes\.md/);
  await field.fill("words");
  await keys.press("Control+a");
  await keys.press("Control+x");
  await page.getByRole("grid").focus();
  await keys.press("Control+v");
  await expect(page.getByRole("row"), "words are no files").toHaveCount(2);
  await page.goBack();
  await page.getByRole("grid").focus();
  await keys.type("plan");
  await keys.press("Shift+S");
  await expect(line(page, "Plan.txt").getByText("Starred").first()).toBeAttached();
  await keys.press("Control+x");
  await expect(line(page, "Plan.txt")).toHaveCSS("opacity", "0.5");
  await keys.press("Escape");
  await expect(line(page, "Plan.txt"), "it stays after all").toHaveCSS("opacity", "1");
  await keys.type("plan");
  await keys.press("Control+x");
  await line(page, "Copies").getByRole("link").click();
  await expect(page.getByRole("row")).toHaveCount(2);
  await keys.press("Control+v");
  await expect(page.getByRole("row")).toHaveCount(3);
  await page.goBack();
  await expect(line(page, "Plan.txt")).toHaveCount(0);

  await page.getByRole("grid").focus();
  await keys.type("notes");
  await keys.press("F2");
  await expect(dialog.getByLabel("Name")).toHaveValue("Notes.md");
  await keys.press("Escape");
  await keys.press("Delete");
  await expect(line(page, "Notes.md")).toHaveCount(0);
  await keys.press("/");
  await expect(page.getByRole("searchbox", { name: "Search files" })).toBeFocused();
  await keys.type("?S");
  await expect(dialog, "in a field a letter is only a letter").toHaveCount(0);
});

test("search finds a part of a name everywhere", async ({ browser, isMobile }) => {
  const page = await withFiles(browser);
  if (isMobile) await page.getByRole("link", { name: "Search" }).click();
  const field = page.getByRole("searchbox", { name: "Search files" });
  await field.fill("EA.t");
  await expect(line(page, "Sea.txt")).toBeVisible();
  await expect(line(page, "Sea.txt")).toContainText("Photos");
  await checkScreen(page);
  await field.fill("nothing like this");
  await expect(page.getByText("Nothing found for “nothing like this”")).toBeVisible();
  await checkScreen(page);
  await field.fill("ea");
  await expect(page.getByText("No name begins with “ea”")).toBeVisible();
  await expect(page.getByText(/With three letters/)).toBeVisible();
  await field.fill("sea");
  await expect(line(page, "Sea.txt")).toBeVisible();
  await page.reload();
  await expect(field).toHaveValue("sea");
  await expect(line(page, "Sea.txt")).toBeVisible();
});

test("search finds what is written in a file", async ({ browser, isMobile }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    "Harbour.txt": "The boats leave at nine.",
    "Letter.pdf": readFileSync("../server/helper/tests/files/letter.pdf"),
    "Plan.txt": "First the harbour, then the lighthouse. The harbour is small.",
  });
  await page.reload();
  if (isMobile) await page.getByRole("link", { name: "Search" }).click();
  const field = page.getByRole("searchbox", { name: "Search files" });
  await field.fill("harb");
  const inside = page.getByRole("rowgroup", { name: "Inside files" });
  await expect(inside.getByRole("row"), "each file is there once").toHaveCount(1);
  await expect(inside.locator("mark")).toHaveText(["harbour", "harbour"]);
  await expect(page.getByRole("row")).toHaveCount(2);
  await checkScreen(page);
  await page.getByRole("grid").focus();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(line(page, "Plan.txt"), "from one part into the next").toHaveAttribute(
    "aria-selected",
    "true",
  );
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Plan.txt" })).toBeVisible();
  await page.goBack();

  await field.fill("lighthouse lease");
  await expect(line(page, "Letter.pdf")).toContainText("A lease for the lighthouse");
  await field.fill("no such words");
  await expect(page.getByText("Nothing found for “no such words”")).toBeVisible();

  // The answer takes a while: nobody says that there is nothing, and what is old looks like it.
  let answer = Promise.withResolvers<void>();
  await page.route(/search\/inside/, async (route) => {
    await answer.promise;
    await route.continue();
  });
  await field.fill("small harbour");
  await expect(page.getByRole("status", { name: "Loading" })).toBeVisible();
  await expect(page.getByText("Inside files")).toBeVisible();
  await expect(page.getByText("Nothing found")).toBeHidden();
  answer.resolve();
  await expect(inside.getByRole("row")).toHaveCount(1);
  await expect(inside).not.toHaveAttribute("aria-busy");
  answer = Promise.withResolvers<void>();
  await field.fill("boats leave");
  await expect(inside).toHaveAttribute("aria-busy", "true");
  await expect(line(page, "Plan.txt")).toBeVisible();
  answer.resolve();
  await expect(line(page, "Harbour.txt")).toBeVisible();
  await expect(inside).not.toHaveAttribute("aria-busy");
  await page.unroute(/search\/inside/);

  // What the search says about itself: it is not done yet, or it does not answer.
  await page.route(/search\/inside/, async (route) =>
    route.fulfill({ json: { files: [], unread: 1234 } }),
  );
  await field.fill("harbour master");
  await expect(page.getByText("1,234 new files are not read yet")).toBeVisible();
  await page.unroute(/search\/inside/);
  await page.route(/search\/inside/, async (route) => route.fulfill({ status: 500 }));
  await field.fill("harbours");
  await expect(page.getByRole("alert").getByText("does not answer")).toBeVisible();
  await expect(page.getByText("No name with “harbours”")).toBeVisible();
  await checkScreen(page);
});

test("what the search finds later does not move the rest away", async ({ browser }) => {
  const { page } = await newPerson(browser);
  const files = { "1.txt": "a barn owl", "2.txt": "an owl", "3.txt": "owl, owl, owl" };
  await putFiles(page, files);
  await areRead(page);
  const names = page.getByRole("rowgroup", { name: "Inside files" }).getByRole("link");
  await page.goto("/search?text=owl");
  await expect(names).toHaveCount(3);
  const all = await names.allTextContents();
  let times = 0;
  await page.route(/search\/inside/, async (route) => {
    const answer = await route.fetch();
    const { files: found } = await answer.json();
    // The first time, the best one is still being read.
    const json = times++ ? { files: found, unread: 0 } : { files: found.slice(1), unread: 1 };
    await route.fulfill({ json });
  });
  await page.reload();
  await expect(names).toHaveText(all.slice(1));
  await expect(names).toHaveText([...all.slice(1), all[0]!], { timeout: 8000 });
});

test("whichever answer of the search comes first", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "owl.txt": "a bird", "birds.txt": "an owl" });
  await areRead(page);
  for (const late of [/api\/search\?/, /search\/inside/]) {
    const answer = Promise.withResolvers<void>();
    await page.route(late, (route) => answer.promise.then(() => route.continue()));
    const [first] = await Promise.all([
      page.waitForResponse((it) => it.url().includes("/api/search") && !late.test(it.url())),
      page.goto("/search?text=owl"),
    ]);
    await first.finished();
    answer.resolve();
    await expect(line(page, "owl.txt")).toBeVisible();
    await expect(line(page, "birds.txt")).toBeVisible();
    await page.unroute(late);
  }
});

test("as tiles or as a list, in any order", async ({ browser, isMobile }) => {
  const page = await withFiles(browser);
  const links = page.getByRole("row").getByRole("link");
  const names = () => links.evaluateAll((all) => all.map((link) => link.ariaLabel));
  await page.getByRole("button", { name: "Show as tiles" }).click();
  await expect(page.getByRole("rowgroup", { name: "Folders" })).toBeVisible();
  await checkScreen(page);
  await page.reload();
  await expect(page.getByRole("rowgroup", { name: "Folders" }), "remembered").toBeVisible();
  await page.getByRole("button", { name: "Sort by: Name" }).click();
  await page.getByRole("menuitemradio", { name: "Largest first" }).click();
  await expect.poll(names).toEqual(["Photos", "Plan.txt", "Notes.md", "Budget.txt"]);
  await page.getByRole("button", { name: "Show as list" }).click();
  if (isMobile) return;
  await page.getByRole("button", { name: "Name", exact: true }).click();
  await expect.poll(names).toEqual(["Photos", "Budget.txt", "Notes.md", "Plan.txt"]);
  await page.getByRole("button", { name: "Name, sorted upwards" }).click();
  await expect.poll(names).toEqual(["Photos", "Plan.txt", "Notes.md", "Budget.txt"]);
});

test("everything from the keyboard", async ({ browser, isMobile }) => {
  test.skip(isMobile, "phones have none");
  const page = await withFiles(browser);
  await page.getByRole("button", { name: "Size", exact: true }).focus();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("grid")).toBeFocused();
  expect(await page.evaluate(() => scrollY), "the page does not jump").toBe(0);
  await page.keyboard.press("ArrowDown");
  await expect(line(page, "Budget.txt")).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("complementary").getByText("Who has access")).toBeVisible();
  await checkScreen(page);
  await page.keyboard.press("Shift+ArrowDown");
  await expect(page.getByRole("status").filter({ hasText: "2 selected" })).toBeVisible();
  await checkScreen(page);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("row", { selected: true })).toHaveCount(0);

  await page.keyboard.press("p");
  await page.keyboard.press("l");
  await expect(line(page, "Plan.txt")).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("F2");
  await expect(page.getByRole("dialog").getByLabel("Name")).toBeFocused();
  await page.keyboard.type("Idea");
  await page.keyboard.press("Enter");
  await expect(line(page, "Idea.txt"), "the ending stays").toBeVisible();
  await expect(page.getByRole("grid"), "where the keyboard was").toBeFocused();

  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Idea.txt" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("grid"), "it goes on from there").toBeFocused();
  await expect(line(page, "Idea.txt")).toHaveAttribute("aria-selected", "true");

  await page.keyboard.press("Home");
  await page.keyboard.press("Enter");
  await expect(line(page, "Sea.txt")).toBeVisible();
  await page.goBack();
  await page.getByRole("grid").focus();
  await page.keyboard.press("Control+a");
  await page.keyboard.press("Delete");
  await expect(page.getByText("4 moved to the bin")).toBeVisible();
  await expect(page.getByRole("row")).toHaveCount(0);
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(page.getByRole("row")).toHaveCount(4);
});

test("with the mouse: select, pull into a folder, right click", async ({ browser, isMobile }) => {
  test.skip(isMobile, "phones have none");
  const page = await withFiles(browser);
  const nextTo = { position: { x: 400, y: 20 } };
  await line(page, "Budget.txt").click(nextTo);
  await line(page, "Notes.md").click({ ...nextTo, modifiers: ["ControlOrMeta"] });
  await expect(page.getByRole("row", { selected: true })).toHaveCount(2);
  const panel = page.getByRole("complementary");
  await expect(panel.getByText("1 kB"), "of both together").toBeVisible();
  await line(page, "Photos").click({ ...nextTo, modifiers: ["ControlOrMeta"] });
  await expect(panel.getByText("3 selected")).toBeVisible();
  await expect(panel.getByText("1 kB"), "nobody knows how big a folder is").toHaveCount(0);
  await panel.getByRole("button", { name: "Clear selection" }).click();
  await expect(page.getByRole("row", { selected: true })).toHaveCount(0);
  await line(page, "Budget.txt").click(nextTo);
  await page.mouse.click(500, 700);
  await expect(page.getByRole("row", { selected: true }), "a click on nothing").toHaveCount(0);
  await line(page, "Budget.txt").click(nextTo);
  await line(page, "Notes.md").click({ ...nextTo, modifiers: ["ControlOrMeta"] });
  await line(page, "Notes.md").dragTo(line(page, "Photos"), { sourcePosition: nextTo.position });
  await expect(page.getByText("2 moved to Photos")).toBeVisible();
  await expect(page.getByRole("row")).toHaveCount(2);

  await line(page, "Photos").dblclick(nextTo);
  await expect(page.getByRole("row")).toHaveCount(3);
  await line(page, "Notes.md").dragTo(page.getByRole("link", { name: "My files" }).last(), {
    sourcePosition: nextTo.position,
  });
  await expect(page.getByRole("row"), "into the folder above").toHaveCount(2);
  await line(page, "Sea.txt").click({ ...nextTo, button: "right" });
  await expect(page.getByRole("menuitem", { name: "Versions" })).toBeVisible();
  await checkScreen(page);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toHaveCount(0);
});

test("the same menu on quick access and in the bin", async ({ browser, isMobile }) => {
  const page = await withFiles(browser);
  /** With a mouse the right button. A finger that stays sends the same event on Android. */
  const askFor = (it: Locator) =>
    isMobile
      ? it.getByText(/txt/).first().dispatchEvent("contextmenu")
      : it.click({ button: "right" });
  await line(page, "Photos").getByRole("link").click();
  const isKnown = page.waitForResponse(/\/opened$/);
  await line(page, "Sea.txt").getByRole("link").click();
  await isKnown;
  await page.goto("/");
  const quick = page.getByRole("region", { name: "Quick access" }).getByRole("listitem");
  await askFor(quick);
  await expect(page.getByRole("menuitem", { name: "Versions" })).toBeVisible();
  await checkScreen(page);
  await page.getByRole("menuitem", { name: "Rename" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Name").fill("Lake.txt");
  await dialog.getByRole("button", { name: "Rename" }).click();
  await expect(quick).toContainText("Lake.txt");
  await expect(page.getByRole("row"), "it stays in its own folder").toHaveCount(4);
  await askFor(quick);
  await page.getByRole("menuitem", { name: "Open" }).click();
  await expect(page.getByRole("dialog", { name: "Lake.txt" })).toBeVisible();
  await page.goBack();
  await askFor(quick);
  await page.getByRole("menuitem", { name: "Move to bin" }).click();
  await expect(quick).toHaveCount(0);

  await goTo(page, "Bin");
  await askFor(page.getByRole("row").filter({ hasText: "Lake.txt" }));
  await page.getByRole("menuitem", { name: "Restore" }).click();
  await expect(page.getByText("The bin is empty")).toBeVisible();
});

test("beside the list only what is selected", async ({ browser, isMobile }) => {
  test.skip(isMobile, "there is no room for it");
  const page = await withFiles(browser);
  const nextTo = { position: { x: 400, y: 20 } };
  const panel = page.getByRole("complementary");
  const list = page.getByRole("grid");
  await expect(panel).toHaveCount(0);
  const wide = (await list.boundingBox())!.width;
  await line(page, "Budget.txt").click(nextTo);
  await expect(panel.getByText("Budget.txt")).toBeVisible();
  expect((await list.boundingBox())!.width).toBeLessThan(wide - 300);
  await page.keyboard.press("Escape");
  await expect(panel).toHaveCount(0);
  expect((await list.boundingBox())!.width).toBe(wide);

  // What was selected in another folder is nothing here, and the way back begins without it.
  await line(page, "Photos").click(nextTo);
  await line(page, "Photos").getByRole("link").click();
  await expect(line(page, "Sea.txt")).toBeVisible();
  await expect(panel).toHaveCount(0);
  await line(page, "Sea.txt").click(nextTo);
  await expect(panel.getByText("Sea.txt")).toBeVisible();
  await page.goBack();
  await expect(line(page, "Budget.txt")).toBeVisible();
  await expect(panel).toHaveCount(0);

  // It goes away while it is selected: somebody else deleted it.
  await line(page, "Budget.txt").click(nextTo);
  await page.request.delete(`/api/items/${await line(page, "Budget.txt").getAttribute("data-id")}`);
  await expect(line(page, "Budget.txt")).toHaveCount(0);
  await expect(panel).toHaveCount(0);
  await expect(line(page, "Plan.txt")).toBeVisible();
});

test("a tile opens with two clicks, also if it moves away in between", async ({
  browser,
  isMobile,
}) => {
  test.skip(isMobile, "there a tap opens it");
  const { page } = await newPerson(browser);
  const many = Array.from({ length: 60 }, (_, n) => [`${100 + n}.txt`, `text ${n}`]);
  await putFiles(page, Object.fromEntries(many));
  await page.reload();
  await page.getByRole("button", { name: "Show as tiles" }).click();
  const panel = page.getByRole("complementary");
  const name = await page.getByRole("row").nth(21).getByRole("link").getAttribute("aria-label");
  const tile = line(page, name!);
  await tile.evaluate((it) => it.scrollIntoView({ block: "center" }));
  const heightOf = async () => (await tile.boundingBox())!.y;
  const before = (await tile.boundingBox())!;
  const middle = [before.x + before.width / 2, before.y + 40] as const;

  // With the panel beside them there are fewer in a row, so nearly all of them move.
  await page.mouse.click(...middle);
  await expect(panel.getByText(name!)).toBeVisible();
  expect((await tile.boundingBox())!.x, "it moved").not.toBeCloseTo(before.x, 0);
  expect(await heightOf(), "but not up or down").toBeCloseTo(before.y, 0);
  await page.mouse.down({ clickCount: 2 });
  await page.mouse.up({ clickCount: 2 });
  await expect(page.getByRole("dialog", { name: name! }), "slowly").toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("grid")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(panel).toHaveCount(0);
  await expect.poll(heightOf).toBeCloseTo(before.y, 0);

  await page.mouse.dblclick(...middle);
  await expect(page.getByRole("dialog", { name: name! }), "quickly").toBeVisible();
});

test("everything about the open folder", async ({ browser }) => {
  const page = await withFiles(browser);
  const dialog = page.getByRole("dialog");
  await expect(page.getByRole("button", { name: /^More options for My files/ })).toHaveCount(0);
  await line(page, "Photos").getByRole("link").click();
  await expect(line(page, "Sea.txt")).toBeVisible();
  const more = (name: string) => page.getByRole("button", { name: `More options for ${name}` });
  await checkScreen(page);
  const isCut = await page.getByRole("heading", { name: "Photos" }).evaluate((title) => {
    document.documentElement.style.fontSize = "200%";
    const isCutNow = title.scrollWidth > title.clientWidth;
    document.documentElement.style.fontSize = "";
    return isCutNow;
  });
  expect(isCut, "its name can be read with letters twice as big").toBe(false);
  await more("Photos").click();
  await expect(page.getByRole("menuitem", { name: "Open", exact: true })).toHaveCount(0);
  await page.getByRole("menuitem", { name: "Rename" }).click();
  await dialog.getByLabel("Name").fill("Pictures");
  await dialog.getByRole("button", { name: "Rename" }).click();
  await expect(page.getByRole("heading", { name: "Pictures" })).toBeVisible();
  await more("Pictures").click();
  await page.getByRole("menuitem", { name: "Details" }).click();
  const details = detailsIn(page);
  await expect(details.getByText("Who has access")).toBeVisible();
  await expect(details.getByRole("button", { name: "Open", exact: true })).toHaveCount(0);
  await details.getByRole("button", { name: "Close" }).click();
  await more("Pictures").click();
  await page.getByRole("menuitem", { name: "Move to bin" }).click();
  await expect(line(page, "Budget.txt"), "the folder above").toBeVisible();
  await expect(line(page, "Pictures")).toHaveCount(0);
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(line(page, "Pictures")).toBeVisible();
});

test("with a finger: a tap opens, staying selects", async ({ browser, isMobile }) => {
  test.skip(!isMobile, "only phones have one");
  const page = await withFiles(browser);
  const chrome = await page.context().newCDPSession(page);
  const box = (await line(page, "Budget.txt").boundingBox())!;
  const touchPoints = [{ x: box.x + 200, y: box.y + 20 }];
  await chrome.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints });
  await expect(page.getByRole("row", { selected: true })).toHaveCount(1);
  await chrome.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await line(page, "Notes.md").tap();
  await expect(page.getByRole("status").filter({ hasText: "2 selected" })).toBeVisible();
  await checkScreen(page);
  await page.getByRole("button", { name: "Clear selection" }).tap();
  await line(page, "Notes.md").tap();
  await expect(page.getByRole("dialog", { name: "Notes.md" })).toBeVisible();
  await page.goBack();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await line(page, "Photos").tap();
  await expect(line(page, "Sea.txt")).toBeVisible();
});

test("old versions of a file", async ({ browser }) => {
  const page = await withFiles(browser);
  await putFiles(page, { "Budget.txt": "thirteen" });
  await choose(page, "Budget.txt", "Versions");
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByRole("listitem")).toHaveCount(2);
  await checkScreen(page);
  await dialog.getByRole("button", { name: /^Restore/ }).click();
  await expect(dialog.getByRole("listitem")).toHaveCount(3);
  await dialog.getByRole("button", { name: "Close" }).click();
  await line(page, "Budget.txt").getByRole("link").click();
  await expect(dialog.getByText("twelve")).toBeVisible();
});

test("a folder that is gone says so", async ({ browser }) => {
  const page = await withFiles(browser);
  await page.goto(`/folder/${crypto.randomUUID()}`);
  await expect(page.getByText("This folder is not here")).toBeVisible();
  await checkScreen(page);
});

test("what the server refuses is not shown as done", async ({ browser }) => {
  const page = await withFiles(browser);
  await choose(page, "Plan.txt", "Move to bin");
  await expect(line(page, "Plan.txt")).toHaveCount(0);
  await page.route("**/restore", (route) =>
    route.fulfill({ status: 503, json: { message: "Not now." } }),
  );
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(page.getByRole("alert").filter({ hasText: /./ })).toBeVisible();
  await expect(line(page, "Plan.txt"), "it is still in the bin").toHaveCount(0);
});

test("a folder that somebody else changes while it is still loading", async ({ browser }) => {
  const page = await withFiles(browser);
  const many = Array.from({ length: 1500 }, (_, n) => [`Many/${1000 + n}.txt`, ""]);
  await putFiles(page, Object.fromEntries(many.slice(0, 900)));
  await putFiles(page, Object.fromEntries(many.slice(900)));
  let begun = 0;
  const { promise: wait, resolve: release } = Promise.withResolvers<void>();
  await page.route(/folders\/[^/]+\?/, async (route) => {
    if (route.request().url().includes("after=")) await wait;
    else begun += 1;
    await route.continue();
  });
  await page.reload();
  await line(page, "Many").getByRole("link").click();
  await expect(line(page, "1000.txt")).toBeVisible();
  begun = 0;
  await putFiles(page, { "Many/0 new.txt": "new" });
  await expect(line(page, "0 new.txt"), "at once").toBeVisible();
  release();
  await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "1501");
  await expect(line(page, "0 new.txt"), "and it stays").toBeVisible();
  expect(begun, "it did not begin again").toBe(0);
});
