import { expect } from "@playwright/test";
import {
  checkScreen,
  choose,
  detailsIn,
  goTo,
  line,
  newPerson,
  putFiles,
  test,
} from "./screens.ts";

test("tags: my own words, across folders", async ({ browser, isMobile }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Trip/Map.txt": "a map", "Bill.txt": "12", "Plan.txt": "one" });
  await page.goto("/");
  await goTo(page, "Tags");
  await expect(page.getByText("No tags yet")).toBeVisible();
  await checkScreen(page);

  await goTo(page, "Files");
  await choose(page, "Bill.txt", "Tags");
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Find or add a tag").fill("Tax");
  await dialog.getByRole("button", { name: "Add “Tax”" }).click();
  await expect(dialog.getByRole("checkbox", { name: "Tax" })).toBeChecked();
  await dialog.getByLabel("Find or add a tag").fill("Italy");
  await dialog.getByRole("button", { name: "Add “Italy”" }).click();
  await expect(dialog.getByRole("checkbox")).toHaveCount(2);
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Close" }).click();
  await expect(line(page, "Bill.txt")).toContainText("Tags: Italy, Tax");

  // Two at once, and one of them has it already.
  await line(page, "Bill.txt").getByRole("checkbox").click();
  await line(page, "Trip").getByRole("checkbox").click();
  if (isMobile) {
    await page.getByRole("button", { name: "More options for 2 selected" }).click();
    await page.getByRole("menuitem", { name: "Tags" }).click();
  } else await page.keyboard.press("Shift+T");
  const italy = dialog.getByRole("checkbox", { name: "Italy" });
  await expect(italy).toHaveJSProperty("indeterminate", true);
  await italy.click();
  await expect(italy).toBeChecked();
  await dialog.getByRole("button", { name: "Close" }).click();
  await expect(line(page, "Trip")).toContainText("Italy");
  await page.keyboard.press("Escape");

  await goTo(page, "Tags");
  await expect(page.getByRole("link", { name: /Italy/ })).toBeVisible();
  await checkScreen(page);
  await page.getByRole("link", { name: /Italy/ }).click();
  await expect(page.getByRole("row")).toHaveCount(2);
  await choose(page, "Trip", "Details");
  await detailsIn(page).getByRole("button", { name: "Change" }).click();
  await dialog.getByRole("checkbox", { name: "Italy" }).last().click();
  await dialog.getByRole("button", { name: "Close" }).click();
  await expect(line(page, "Trip"), "it leaves the list").toHaveCount(0);

  await page.reload();
  await page.getByRole("button", { name: "More options for Italy" }).click();
  await page.getByRole("menuitem", { name: "Rename" }).click();
  await dialog.getByLabel("Name").fill("Rome");
  await dialog.getByRole("button", { name: "Rename" }).click();
  await expect(page.getByRole("heading", { name: "Rome", exact: true })).toBeVisible();
  await expect(line(page, "Bill.txt")).toContainText("Rome");
  await page.getByRole("button", { name: "More options for Rome" }).click();
  await page.getByRole("menuitem", { name: "Delete tag" }).click();
  await dialog.getByRole("button", { name: "Delete tag" }).click();
  await expect(page.getByRole("link", { name: /Tax/ })).toBeVisible();
  await expect(page.getByRole("link", { name: /Rome/ })).toHaveCount(0);
});
