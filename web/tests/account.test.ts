import { expect } from "@playwright/test";
import {
  checkScreen,
  codeOf,
  expectTrouble,
  logIn,
  newBrowser,
  newPerson,
  setHidden,
  test,
} from "./screens.ts";

test("a finger is enough to log in", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await page.goto("/settings");
  await page.getByRole("button", { name: "Add a passkey" }).click();
  await expect(page.getByRole("button", { name: /^Remove: Passkey, Chrome on/ })).toBeVisible();
  await checkScreen(page);
  await page.getByRole("button", { name: "Add a passkey" }).click();
  await expectTrouble(page, "already has a passkey for Raff");

  await page.getByRole("button", { name: "Log out", exact: true }).click();
  await page.getByRole("button", { name: "Use a passkey" }).click();
  await expect(page).toHaveURL("/");
  await page.goto("/settings");
  await expect(page.getByText("Last used just now")).toBeVisible();
  await page.getByRole("button", { name: "Remove" }).click();
  await checkScreen(page);
  await page.getByRole("dialog").getByRole("button", { name: "Remove" }).click();
  await expect(page.getByRole("button", { name: /^Remove: Passkey/ })).toBeHidden();
  await expect(page.locator("#content"), "the button is gone").toBeFocused();

  // The browser still offers it, but Raff does not know it any more.
  await page.getByRole("button", { name: "Log out", exact: true }).click();
  await page.getByRole("button", { name: "Use a passkey" }).click();
  await expect(page.getByText("This passkey does not work here.")).toBeVisible();
});

test("an authenticator app, and what happens without the phone", async ({ browser }) => {
  const { page, email } = await newPerson(browser);
  await page.goto("/settings");
  await page.getByRole("button", { name: "Set up" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByRole("img", { name: "QR code" })).toBeVisible();
  await checkScreen(page);
  await dialog.getByLabel("Code from your authenticator app").fill("000000");
  await dialog.getByRole("button", { name: "Turn on" }).click();
  await expectTrouble(page, "Use the newest one");
  const secret = (await dialog.locator("code").textContent())!.trim();
  await dialog.getByLabel("Code from your authenticator app").fill(codeOf(secret));
  await dialog.getByRole("button", { name: "Turn on" }).click();
  await expect(dialog.getByRole("heading", { name: "Recovery codes" })).toBeVisible();
  await checkScreen(page);
  const recovery = (await dialog.locator("code").textContent())!.trim();
  expect(recovery.split("\n")).toHaveLength(10);
  await dialog.getByRole("button", { name: "I saved them" }).click();
  await expect(page.getByText("On · 10 recovery codes left")).toBeVisible();

  await page.getByRole("button", { name: "Log out", exact: true }).click();
  await logIn(page, { email });
  await expect(page.getByRole("heading", { name: "Two-factor authentication" })).toBeVisible();
  await checkScreen(page);
  await page.getByLabel("Code from your authenticator app").fill("000000");
  await page.getByRole("button", { name: "Log in" }).click();
  await expectTrouble(page, "This code is wrong");
  await page.getByLabel("Code from your authenticator app").fill(codeOf(secret, 1));
  await page.getByRole("button", { name: "Log in" }).click();
  await expect(page).toHaveURL("/");

  const laptop = await newBrowser(browser);
  await laptop.goto("/login?to=/settings");
  await logIn(laptop, { email });
  await laptop.getByLabel("Code from your authenticator app").fill(recovery.split("\n")[0]!);
  await laptop.getByRole("button", { name: "Log in" }).click();
  await expect(laptop.getByText("On · 9 recovery codes left")).toBeVisible();
  await laptop.getByRole("button", { name: "Turn off" }).click();
  await laptop.getByRole("dialog").getByRole("button", { name: "Turn off" }).click();
  await expect(laptop.getByRole("button", { name: "Set up" })).toBeVisible();
});

test("a new password logs out all other devices", async ({ browser }) => {
  const { page, email } = await newPerson(browser);
  const laptop = await newBrowser(browser);
  await laptop.goto("/login");
  await logIn(laptop, { email });
  await expect(laptop).toHaveURL("/");

  await page.goto("/settings");
  await page.getByRole("button", { name: "Change: Password" }).click();
  const dialog = page.getByRole("dialog");
  await checkScreen(page);
  await dialog.getByLabel("Current password").fill("not the password");
  await dialog.getByLabel("New password", { exact: true }).fill("another horse battery");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expectTrouble(page, "is wrong");
  await dialog.getByLabel("Current password").fill("correct horse battery");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole("button", { name: "Change: Password" })).toBeFocused();
  await expect(laptop, "it notices by itself").toHaveURL("/login");
});

test("a lost device is logged out from here", async ({ browser }) => {
  const { page, email } = await newPerson(browser);
  const lost = await newBrowser(browser);
  await lost.goto("/login?to=/settings");
  await logIn(lost, { email });
  await expect(lost.getByText("This device ·")).toBeVisible();

  await page.goto("/settings");
  const line = page.getByRole("listitem").filter({ hasText: /used .* · 198\.18\./ });
  await setHidden(lost, true);
  // It is only gone from the list when it is really logged out.
  await expect(line).toBeVisible();
  await page.context().setOffline(true);
  await line.getByRole("button", { name: "Log out" }).click();
  const sure = page.getByRole("dialog", { name: /^Log out / });
  await sure.getByRole("button", { name: "Log out" }).click();
  await expect(sure).toContainText("Can't reach Raff");
  await page.context().setOffline(false);
  await sure.getByRole("button", { name: "Log out" }).click();
  await expect(line).toBeHidden();
  // Whatever it does next, it is out.
  await lost.getByRole("button", { name: "Set up" }).click();
  await expect(lost).toHaveURL(/\/login/);
});

test("before something important, Raff asks again who it is", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await page.goto("/settings");
  // Nobody wants to wait ten minutes here, so the browser hears the question at once.
  const question = { status: 428, json: { message: "Please prove again who you are." } };
  await page.route("/api/me/codes/new", (route) => route.fulfill(question), { times: 2 });

  await page.getByRole("button", { name: "Set up" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByRole("heading", { name: "Confirm it's you" })).toBeVisible();
  await expect(dialog.getByLabel("Password", { exact: true })).toBeVisible();
  await checkScreen(page);
  await page.keyboard.press("Escape");
  await expect(dialog, "and nothing more is said about it").toHaveCount(0);
  await expect(page.getByRole("alert").filter({ hasText: /./ })).toHaveCount(0);

  await page.getByRole("button", { name: "Set up" }).click();
  await dialog.getByLabel("Password", { exact: true }).fill("not the password");
  await dialog.getByRole("button", { name: "Continue" }).click();
  await expectTrouble(page, "is wrong");
  await dialog.getByLabel("Password", { exact: true }).fill("correct horse battery");
  await dialog.getByRole("button", { name: "Continue" }).click();
  await expect(
    dialog.getByRole("heading", { name: "Set up your authenticator app" }),
  ).toBeVisible();
});

test("the version, and whether there is a newer one", async ({ browser }) => {
  const { page } = await newPerson(browser);
  const link = "https://github.com/raffdrive/raff/releases/tag/v9.0.0";
  const newest = { version: "9.0.0", link, forServer: true, forApp: false };
  await page.route("/api/version", (route) => route.fulfill({ json: { server: "8.1.0", newest } }));
  await page.goto("/settings");
  await expect(page.getByText("Raff 8.1.0")).toBeVisible();
  await expect(page.getByText("Version 9.0.0 is out")).toBeVisible();
  await expect(page.getByRole("link", { name: "What's new" })).toHaveAttribute("href", link);
  await checkScreen(page);
});
