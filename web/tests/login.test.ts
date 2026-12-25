import { expect, test } from "@playwright/test";
import { checkScreen, expectTrouble, logIn } from "./screens.ts";

test.use({ storageState: { cookies: [], origins: [] } });

test("logging in leads to where they wanted to go, and logging out ends it", async ({ page }) => {
  await page.goto("/settings");
  await expect(page).toHaveURL(/\/login/);
  await checkScreen(page);

  await logIn(page, { password: "not the password" });
  await expectTrouble(page, "is wrong");
  await checkScreen(page);

  await logIn(page);
  await expect(page).toHaveURL("/settings");
  await page.reload();
  await expect(page.getByText("sam@example.com")).toBeVisible();

  await page.getByRole("button", { name: "Log out", exact: true }).click();
  await expect(page).toHaveURL("/login");
  await page.goBack();
  await expect(page).toHaveURL(/\/login/);
});

test("a link cannot lead out of Raff after the login", async ({ page }) => {
  await page.goto("/login?to=//example.com/");
  await logIn(page);
  await expect(page).toHaveURL("/");
});

test("without an answer from the server, it says so and offers to try again", async ({ page }) => {
  await page.route("/api/start", (route) => route.abort());
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Raff does not answer" })).toBeVisible();
  await checkScreen(page);

  await page.unroute("/api/start");
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(page).toHaveURL(/\/login/);
});

test("an address that does not exist", async ({ page }) => {
  await page.goto("/nothing/here");
  await expect(page.getByRole("heading", { name: "There is nothing here" })).toBeVisible();
  await checkScreen(page);
});
