import { expect, type Page, test } from "@playwright/test";
import { checkScreen, expectTrouble, newBrowser, newPerson } from "./screens.ts";

/** At the SSO, which is a real Dex. */
async function atTheSso(page: Page, email: string) {
  await page.getByPlaceholder("email address").fill(email);
  await page.getByPlaceholder("password").fill("dex");
  await page.getByRole("button", { name: "Login" }).click();
}

test("SSO only: one button, and no other way in", async ({ page, browser }) => {
  const { page: ida } = await newPerson(browser);
  await page.goto("/admin/server");
  await page.getByRole("button", { name: "Turn on: Only SSO" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByText("has not connected an SSO yet")).toBeVisible();
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Turn on" }).click();
  await expectTrouble(page, "no admin could log in any more");
  await dialog.getByRole("button", { name: "Cancel" }).click();

  await page.goto("/settings");
  await page.getByRole("button", { name: "Connect Dex" }).click();
  await atTheSso(page, "sam@example.com");
  await expect(page.getByText("Connected", { exact: true })).toBeVisible();
  await page.goto("/admin/server");
  await page.getByRole("button", { name: "Turn on: Only SSO" }).click();
  await dialog.getByRole("button", { name: "Turn on" }).click();
  await expect(page.getByText("Nobody gets in with a password")).toBeVisible();
  await checkScreen(page);
  await page.goto("/settings");
  await expect(page.getByText("Connected", { exact: true })).toBeVisible();
  await expect(page.getByText("Authenticator app")).toBeHidden();
  await checkScreen(page);

  const phone = await newBrowser(browser);
  await phone.goto("/");
  await expect(phone.getByRole("button")).toHaveCount(1);
  await expect(phone.getByRole("textbox")).toHaveCount(0);
  await checkScreen(phone);
  await phone.getByRole("button", { name: "Continue with Dex" }).click();
  await atTheSso(phone, "sam@example.com");
  await expect(phone.getByRole("heading", { name: "My files" })).toBeVisible();

  // Ida is logged in and has no SSO yet. She can still connect it herself.
  await ida.goto("/settings");
  await ida.getByRole("button", { name: "Connect Dex" }).click();
  await atTheSso(ida, "ida@example.com");
  await expect(ida.getByText("Connected", { exact: true })).toBeVisible();

  await page.goto("/admin/server");
  await page.getByRole("button", { name: "Turn off: Only SSO" }).click();
  await expect(page.getByText("People can also log in with a password")).toBeVisible();
});
