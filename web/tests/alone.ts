import { readFileSync } from "node:fs";
import { expect, type Locator, type Page } from "@playwright/test";
import {
  checkScreen,
  expectTrouble,
  line,
  newBrowser,
  newPerson,
  putFiles,
  test,
} from "./screens.ts";

// One after the other.
test.describe.configure({ mode: "default" });

/** At the SSO, which is a real Dex. */
async function atTheSso(page: Page, email: string) {
  await page.getByPlaceholder("email address").fill(email);
  await page.getByPlaceholder("password").fill("dex");
  await page.getByRole("button", { name: "Login" }).click();
}

test("SSO only: one button, and no other way in", async ({ page, browser }) => {
  const { page: ida } = await newPerson(browser);
  await page.goto("/admin/server");
  await page.getByRole("button", { name: "Turn on: SSO only" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByText("have not connected an SSO")).toBeVisible();
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Turn on" }).click();
  await expectTrouble(page, "no admin could log in any more");
  await dialog.getByRole("button", { name: "Cancel" }).click();

  await page.goto("/settings");
  await page.getByRole("button", { name: "Connect Dex" }).click();
  await atTheSso(page, "sam@example.com");
  await expect(page.getByRole("button", { name: "Disconnect" })).toBeVisible();
  await page.goto("/admin/server");
  await page.getByRole("button", { name: "Turn on: SSO only" }).click();
  await dialog.getByRole("button", { name: "Turn on" }).click();
  await expect(page.getByText("Passwords and passkeys are disabled")).toBeVisible();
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
  await page.getByRole("button", { name: "Turn off: SSO only" }).click();
  await expect(page.getByText("Passwords and passkeys work too")).toBeVisible();
});

test("what is written in a scan can be found", async ({ page, browser }) => {
  const { page: ida } = await newPerson(browser);
  await putFiles(ida, {
    "IMG_0412.png": readFileSync("../server/helper/tests/files/note.png"),
  });
  await page.goto("/admin/server");
  let row = page.getByRole("listitem").filter({ hasText: "Text in scans and photos" });
  await expect(row).toContainText("only found by their name");
  await checkScreen(page);
  /** It only asks first while files are waiting for it. */
  const turn = async (yes: string, then: Locator) => {
    await row.getByRole("button", { name: yes }).click();
    const sure = page.getByRole("dialog").getByRole("button", { name: yes });
    await expect(sure.or(then)).toBeVisible();
    if (await sure.isVisible()) {
      await checkScreen(page);
      await sure.click();
    }
    await expect(then).toBeVisible();
  };
  await turn("Turn on", row.getByRole("button", { name: "Turn off" }));
  await ida.goto("/search?text=lighthouse+lamp");
  await expect(async () => {
    await ida.reload();
    await expect(line(ida, "IMG_0412.png")).toContainText("Repair of the lighthouse lamp", {
      timeout: 1000,
    });
  }).toPass({ timeout: 30_000 });
  await checkScreen(ida);
  await turn("Turn off", row.getByText("only found by their name"));

  // The same kind of switch, and what all of this needs on the disk.
  row = page.getByRole("listitem").filter({ hasText: "Search by meaning" }).last();
  await turn("Turn off", row.getByText("only found by their words"));
  await checkScreen(page);
  await turn("Turn on", row.getByRole("button", { name: "Turn off" }));
  const database = page.getByRole("listitem").filter({ hasText: "Database" }).last();
  await expect(database).toContainText(/\d MB/);
});
