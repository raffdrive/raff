import { expect, type Page } from "@playwright/test";
import {
  checkScreen,
  choose,
  detailsIn,
  goTo,
  line,
  newBrowser,
  newPerson,
  putFiles,
  test,
} from "./screens.ts";

const dialogOf = (page: Page) => page.getByRole("dialog");

test("a public link to a folder, with a password and an end", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Photos/Sea.txt": "blue", "Photos/Day 1/Boat.txt": "white" });
  await page.reload();
  await choose(page, "Photos", "Share");
  const dialog = dialogOf(page);
  await dialog.getByRole("button", { name: "Create a link" }).click();
  await expect(
    dialog.getByRole("listitem").filter({ hasText: "Anyone with the link" }),
  ).toBeVisible();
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
  await dialogOf(page).getByRole("button", { name: "Done" }).click();
  await goTo(page, "Links");
  await expect(line(page, "Letter.txt")).toContainText(/Until \w+ 15, \d{4}/);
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
  await detailsIn(page).getByRole("button", { name: "Close" }).click();

  const visitor = await newBrowser(browser);
  await visitor.goto(link);
  await expect(dialogOf(visitor).getByText("Dear all")).toBeVisible();
  const details = detailsIn(visitor);
  await dialogOf(visitor)
    .getByRole("button", { name: /^More options/ })
    .click();
  await visitor.getByRole("menuitem", { name: "Details" }).click();
  await expect(details.getByText("1 kB")).toBeVisible();
  await checkScreen(visitor);
  await details.getByRole("button", { name: "Close" }).click();
  await visitor.keyboard.press("Escape");
  await expect(visitor.getByRole("heading", { name: "Letter.txt" })).toBeVisible();
  await visitor.getByRole("button", { name: "Details" }).click();
  await expect(details.getByText("1 kB")).toBeVisible();
  await details.getByRole("button", { name: "Close" }).click();
  await checkScreen(visitor);
  await visitor.goto(link.replace(/#.*/, ""));
  await expect(visitor.getByText("This link does not work")).toBeVisible();
});
