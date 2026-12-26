import { expect, type Page, test } from "@playwright/test";
import { checkScreen, choose, goTo, line, newBrowser, newPerson, putFiles } from "./screens.ts";

const dialogOf = (page: Page) => page.getByRole("dialog");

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
  await dialog.getByLabel("Expires").fill("2040-01-31");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog.getByText(/2040/)).toBeVisible();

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
  const shown = dialogOf(page).getByLabel("Public link", { exact: true });
  const link = (await shown.textContent())!.trim();
  await dialogOf(page).getByRole("button", { name: "Done" }).click();
  await goTo(page, "Links");
  await expect(line(page, "Letter.txt")).toBeVisible();
  await checkScreen(page);

  const visitor = await newBrowser(browser);
  await visitor.goto(link);
  await expect(dialogOf(visitor).getByText("Dear all")).toBeVisible();
  await visitor.keyboard.press("Escape");
  await expect(visitor.getByRole("heading", { name: "Letter.txt" })).toBeVisible();
  await checkScreen(visitor);
  await visitor.goto(link.replace(/#.*/, ""));
  await expect(visitor.getByText("This link does not work")).toBeVisible();
});
