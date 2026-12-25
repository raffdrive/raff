import { expect, test } from "@playwright/test";
import { checkScreen, expectTrouble, newBrowser, newPerson, person } from "./screens.ts";

test("an admin invites somebody and later switches them off", async ({ page, browser }) => {
  const name = `Leo ${crypto.randomUUID()}`;
  await page.goto("/");
  await page.getByRole("link", { name: "Admin" }).click();
  await expect(page.getByText("sam@example.com")).toBeVisible();
  await checkScreen(page);

  await page.getByRole("button", { name: "Invite" }).click();
  const dialog = page.getByRole("dialog");
  await checkScreen(page);
  await dialog.getByLabel("Name").fill(name);
  await dialog.getByLabel("Email").fill("SAM@example.com");
  await dialog.getByRole("button", { name: "Invite" }).click();
  await expectTrouble(page, "has this email already");
  await dialog.getByLabel("Email").fill(`${name.replace(" ", "-")}@example.com`);
  await dialog.getByRole("button", { name: "Invite" }).click();
  const link = (await dialog.getByLabel("Link", { exact: true }).textContent())!.trim();
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Close" }).click();

  const leo = await newBrowser(browser);
  await leo.goto(link);
  await expect(leo.getByRole("heading", { name: `Hello ${name}` })).toBeVisible();
  await checkScreen(leo);
  await leo.getByLabel("New password").fill(person.password);
  await leo.getByRole("button", { name: "Log in" }).click();
  await expect(leo.getByRole("heading", { name: "My files" })).toBeVisible();
  await expect(leo.getByRole("link", { name: "Admin" })).toBeHidden();
  await leo.goto("/admin");
  await expect(leo, "not for them").toHaveURL("/");
  await leo.goto(link);
  await expectTrouble(leo, "This link was used already");
  await checkScreen(leo);
  // A newer link in the same tab changes only what comes after the #.
  await leo.goto(link.replace(/#.*/, "#newer"));
  const asked = await leo.waitForRequest("/api/invited/who");
  expect(asked.postDataJSON()).toEqual({ key: "newer" });

  await page.getByLabel("Search").fill(name.toUpperCase());
  await expect(page.getByRole("listitem")).toHaveCount(1);
  await expect(page.getByRole("listitem")).toContainText("seen this minute");
  await page.getByRole("button", { name: `Change: ${name}` }).click();
  await checkScreen(page);
  await dialog.getByLabel("Switched off").check();
  await expect(dialog.getByRole("button", { name: "Make a new link" })).toBeDisabled();
  const saved = page.waitForRequest("/api/admin/people/*");
  await dialog.getByRole("button", { name: "Save" }).click();
  expect((await saved).postDataJSON(), "only what is different").toEqual({ isOff: true });
  await expect(page.getByRole("listitem")).toContainText("switched off");
  await leo.goto("/settings");
  await expect(leo).toHaveURL(/\/login/);

  await page.getByLabel("Search").fill("nobody has this name");
  await expect(page.getByText("Nobody fits this search.")).toBeVisible();
});

test("what an admin changes about themselves shows everywhere at once", async ({ browser }) => {
  const { page, email } = await newPerson(browser, { isAdmin: true });
  await page.getByRole("link", { name: "Admin" }).click();
  await page.getByLabel("Search").fill(email);
  await expect(page.getByRole("listitem")).toHaveCount(1);
  await page.getByRole("button", { name: "Change: Ida" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Name").fill("Ida Lund");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog).toBeHidden();
  await page.getByRole("link", { name: "Settings" }).click();
  await expect(page.getByText("Ida Lund")).toBeVisible();
});

test("a new link for somebody who lost everything", async ({ page, browser }) => {
  const { page: old, email } = await newPerson(browser);
  await page.goto("/admin");
  await page.getByLabel("Search").fill(email);
  await expect(page.getByRole("listitem")).toHaveCount(1);
  await page.getByRole("button", { name: "Change: Ida" }).click();
  await page.getByRole("button", { name: "Make a new link" }).click();
  const link = (await page.getByLabel("Link", { exact: true }).textContent())!.trim();

  const fresh = await newBrowser(browser);
  await fresh.goto(link);
  await fresh.getByLabel("New password").fill("another horse battery");
  await fresh.getByRole("button", { name: "Log in" }).click();
  await expect(fresh.getByRole("heading", { name: "My files" })).toBeVisible();
  await old.goto("/settings");
  await expect(old, "the lost device").toHaveURL(/\/login/);
});

test("the address, and an SSO that does not answer", async ({ page }) => {
  await page.goto("/admin/server");
  await expect(page.getByText(new URL(page.url()).origin, { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Add an SSO" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByText("/api/sso/callback")).toBeVisible();
  await dialog.getByLabel("Name").fill("Home");
  await dialog.getByLabel("Address of the SSO").fill("http://localhost:1/");
  await expect(dialog.getByText("Without https")).toBeVisible();
  await dialog.getByLabel("Client ID").fill("raff");
  await dialog.getByLabel("Client secret").fill("secret");
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog.getByRole("alert").filter({ hasText: /./ })).toBeVisible();
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByText("http://localhost:1")).toBeHidden();
});
