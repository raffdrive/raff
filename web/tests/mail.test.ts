import { expect } from "@playwright/test";
import { checkScreen, goTo, newPerson, test } from "./screens.ts";

// That mails really arrive is a matter of `server/api/tests/all/mail.rs`.
test("an admin sets up mails", async ({ browser }) => {
  const { page, email } = await newPerson(browser, { isAdmin: true });
  await page.goto("/admin/server");
  const mail = page.getByRole("region", { name: "Email" });
  await expect(mail).toContainText("No email server yet");
  await checkScreen(page);

  await mail.getByRole("button", { name: "Set up: Email" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Sender").fill("raff@example.com");
  await dialog.getByLabel("Email server").fill("smtp.example.invalid");
  await expect(dialog.getByLabel("Port")).toHaveAttribute("placeholder", "465");
  await dialog.getByText("STARTTLS").click();
  await expect(dialog.getByLabel("Port")).toHaveAttribute("placeholder", "587");
  await dialog.getByLabel("User name").fill("raff");
  await dialog.getByLabel("Password", { exact: true }).fill("secret");
  await checkScreen(page);

  // Nothing is saved that does not work, and what they typed stays.
  const save = dialog.getByRole("button", { name: "Save and test" });
  await save.click();
  // How long this takes is up to the DNS where the tests run.
  await expect(dialog.getByRole("alert")).toContainText(
    "There is no server called smtp.example.invalid.",
    { timeout: 20_000 },
  );
  await expect(dialog.getByLabel("Email server")).toHaveValue("smtp.example.invalid");
  await checkScreen(page);

  const server = { host: "smtp.example.com", from: "raff@example.com", security: "starttls" };
  await page.route("/api/admin/mail", (route) => {
    if (route.request().method() === "PUT") return route.fulfill({ status: 204 });
    return route.fulfill({ json: { server, isFixed: false, trouble: null } });
  });
  await save.click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText(`An email is on its way to ${email}.`)).toBeVisible();
  await expect(mail).toContainText("smtp.example.com");
  await expect(mail.getByRole("button", { name: "Send a test" })).toBeVisible();
  await checkScreen(page);
});

test("everybody chooses what comes by mail", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await goTo(page, "Settings");
  const news = page.getByRole("region", { name: "Notifications" });
  // Nobody but an admin can do something about it.
  await expect(news).toContainText("On this device");
  await expect(news).not.toContainText("email");

  await page.route("/api/news/mails", async (route) => {
    if (route.request().method() !== "GET") return route.continue();
    const json = await (await route.fetch()).json();
    await route.fulfill({ json: { ...json, isPossible: true } });
  });
  await page.reload();
  const shares = news.getByLabel("Somebody shares something with me");
  await expect(shares).toBeChecked();
  await expect(news.getByLabel("A new device logs in as me")).toBeChecked();
  await checkScreen(page);
  const saved = page.waitForResponse(
    (it) => it.url().endsWith("/news/mails") && it.request().method() === "PUT",
  );
  await shares.uncheck();
  await saved;
  await page.reload();
  await expect(shares).not.toBeChecked();
  await expect(news.getByLabel("A new device logs in as me")).toBeChecked();
  await expect(news.getByLabel("A file has a virus")).toBeChecked();
  await expect(news.getByLabel("There is a problem with the server")).toHaveCount(0);
});
