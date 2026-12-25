import { expect, test } from "@playwright/test";
import { sam } from "../playwright.config.ts";
import { checkScreen, person } from "./screens.ts";

test("a new Raff is set up with the code from its log", async ({ page }) => {
  await page.goto("/");
  await expect(page).toHaveURL("/setup");
  await checkScreen(page);

  await page.getByLabel("Code from the server").fill("00000-00000");
  await page.getByLabel("Name").fill(person.name);
  await page.getByLabel("Email").fill(person.email);
  await page.getByLabel("Password", { exact: true }).fill(person.password);
  await page.getByRole("button", { name: "Set up Raff" }).click();
  await expect(page.getByRole("alert")).toContainText("not the code");
  await checkScreen(page);

  await page.getByLabel("Code from the server").fill(process.env.RAFF_CODE!);
  await page.getByRole("button", { name: "Set up Raff" }).click();
  await expect(page.getByRole("heading", { name: "My files" })).toBeVisible();

  await page.goto("/setup");
  await expect(page, "there is no second setup").toHaveURL("/");
  await page.context().storageState({ path: sam });
});
