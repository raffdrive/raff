import { expect, type Page } from "@playwright/test";
import { checkScreen, expectTrouble, newBrowser, test } from "./screens.ts";

// Desktop and phone run at the same time, so each has a Nora of its own.
const email = () => `nora-${test.info().project.name}@example.com`;

/** At the SSO, which is a real Dex. */
async function atTheSso(page: Page) {
  await page.getByPlaceholder("email address").fill(email());
  await page.getByPlaceholder("password").fill("dex");
  await page.getByRole("button", { name: "Login" }).click();
}

test("somebody comes in with an SSO", async ({ page, browser }) => {
  await page.goto("/admin/server");
  await page.getByRole("button", { name: "Add an SSO" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Name").fill("Dex");
  await dialog.getByLabel("Issuer URL").fill("http://dex:5556");
  await dialog.getByLabel("Client ID").fill("raff");
  await dialog.getByText("PKCE", { exact: true }).click();
  await expect(dialog.getByText("a client ID but no secret")).toBeVisible();
  await expect(dialog.locator("input[type=password]")).toHaveCount(0);
  await dialog.getByText("Client secret", { exact: true }).click();
  await dialog.locator("input[type=password]").fill("secret");
  await dialog.getByLabel("Create accounts automatically").check();
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("http://dex:5556")).toBeVisible();
  await checkScreen(page);

  const nora = await newBrowser(browser);
  await nora.goto("/settings");
  await expect(nora.getByRole("button", { name: "Continue with Dex" })).toBeVisible();
  await checkScreen(nora);
  await nora.getByRole("button", { name: "Continue with Dex" }).click();
  await atTheSso(nora);
  await expect(nora).toHaveURL("/settings");
  await expect(nora.getByText(email())).toBeVisible();
  await expect(nora.getByRole("button", { name: "Disconnect" })).toBeVisible();
  await checkScreen(nora);

  // It is her only way in, so it has to stay.
  await nora.getByRole("button", { name: "Disconnect" }).click();
  await expectTrouble(nora, "This is your only login method");

  // Proving again who she is, also with the SSO.
  const question = { status: 428, json: { message: "Please prove again who you are." } };
  await nora.route("/api/me/passkeys/new", (route) => route.fulfill(question), { times: 2 });
  await nora.getByRole("button", { name: "Add a passkey" }).click();
  await checkScreen(nora);
  await nora.getByRole("dialog").getByRole("button", { name: "Cancel" }).click();
  await expect(nora.getByRole("dialog"), "and nothing more is said about it").toHaveCount(0);
  await expect(nora.getByRole("alert").filter({ hasText: /log in again|prove/i })).toHaveCount(0);
  await nora.getByRole("button", { name: "Add a passkey" }).click();
  // It opens beside the page. After it, what she wanted goes on by itself.
  const opened = nora.waitForEvent("popup");
  await nora.getByRole("dialog").getByRole("button", { name: "Continue with Dex" }).click();
  const beside = await opened;
  await atTheSso(beside);
  await expect.poll(() => beside.isClosed()).toBe(true);
  await expect(nora.getByRole("button", { name: /^Remove: Passkey/ })).toBeVisible();
  await nora.getByRole("button", { name: "Disconnect" }).click();
  await expect(
    nora.getByRole("button", { name: "Disconnect" }),
    "now there is another way in",
  ).toHaveCount(0);

  await nora.getByRole("button", { name: "Connect Dex" }).click();
  await atTheSso(nora);
  await expect(nora.getByRole("button", { name: "Disconnect" })).toBeVisible();

  // The SSO has to ask who they are, or it would only send the same account again.
  const other = await newBrowser(browser);
  await other.goto("/login?problem=EmailTaken");
  const left = other.waitForRequest(/\/api\/sso\/.*\/start$/);
  await other.getByRole("button", { name: "Continue with Dex" }).click();
  expect((await left).postDataJSON()).toMatchObject({ another: true });
});

test("the way back from the SSO works only in the browser that left", async ({ browser }) => {
  const stranger = await newBrowser(browser);
  await stranger.goto("/api/sso/callback?code=stolen&state=stolen");
  await expect(stranger).toHaveURL("/login?problem=TooLate");
  await expectTrouble(stranger, "That took too long");
  await checkScreen(stranger);
});
