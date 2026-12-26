import { expect, type Page, test } from "@playwright/test";
import { checkScreen, choose, goTo, line, newPerson, putFiles, share } from "./screens.ts";

const dialogOf = (page: Page) => page.getByRole("dialog");
const done = (page: Page) => dialogOf(page).getByRole("button", { name: "Done" }).click();

test("two people and one folder, both looking at it", async ({ browser }) => {
  const [{ page: ida }, { page: leo, email }] = [
    await newPerson(browser),
    await newPerson(browser),
  ];
  await putFiles(ida, { "Trip/Plan.txt": "to the sea" });
  await ida.reload();
  await share(ida, "Trip", email, "Can view");
  await checkScreen(ida);
  await done(ida);
  await expect(line(ida, "Trip"), "so everybody sees it").toContainText("Shared with one person");

  // Nothing is loaded again by hand from here on.
  await goTo(leo, "Shared");
  await expect(line(leo, "Trip"), "who it is from").toContainText("Ida");
  await line(leo, "Trip").getByRole("link").click();
  await expect(line(leo, "Plan.txt")).toBeVisible();
  await checkScreen(leo);
  await line(leo, "Plan.txt")
    .getByRole("button", { name: /^More options/ })
    .click();
  await expect(leo.getByRole("menuitem", { name: "Download" })).toBeVisible();
  for (const name of ["Rename", "Move", "Move to bin", "Share"]) {
    await expect(leo.getByRole("menuitem", { name, exact: true }), name).toHaveCount(0);
  }
  await leo.keyboard.press("Escape");

  await line(ida, "Trip").getByRole("link").click();
  await choose(ida, "Plan.txt", "Rename");
  await dialogOf(ida).getByLabel("Name").fill("Route.txt");
  await dialogOf(ida).getByRole("button", { name: "Rename" }).click();
  await expect(line(leo, "Route.txt"), "it changes while Leo looks").toBeVisible();
  await putFiles(ida, { "Trip/Tickets.txt": "two" });
  await expect(line(leo, "Tickets.txt")).toBeVisible();

  await ida.goto("/");
  await choose(ida, "Trip", "Share");
  await dialogOf(ida).getByLabel("What Ida can do").selectOption("Can edit");
  await done(ida);
  await expect(async () => {
    await leo.reload();
    await choose(leo, "Tickets.txt", "Move to bin");
  }).toPass();
  await expect(line(ida, "Trip")).toBeVisible();
  await line(ida, "Trip").getByRole("link").click();
  await expect(line(ida, "Tickets.txt")).toHaveCount(0);

  await ida.goto("/");
  await choose(ida, "Trip", "Share");
  await leo.goto("/shared");
  await line(leo, "Trip").getByRole("link").click();
  await expect(line(leo, "Route.txt")).toBeVisible();
  await dialogOf(ida).getByRole("button", { name: "Remove Ida" }).click();
  await expect(dialogOf(ida).getByRole("button", { name: "Remove Ida" })).toHaveCount(0);
  await done(ida);
  await expect(leo.getByText("This folder is not here"), "while Leo looks at it").toBeVisible();
  await goTo(leo, "Shared");
  await expect(leo.getByText("Nothing shared with you yet")).toBeVisible();
});
