import { expect } from "@playwright/test";
import {
  checkScreen,
  choose,
  expectTrouble,
  goTo,
  line,
  newBrowser,
  newPerson,
  person,
  putFiles,
  select,
  test,
} from "./screens.ts";

test("an admin invites somebody and later switches them off", async ({ page, browser }) => {
  const name = `Leo ${crypto.randomUUID()}`;
  await page.goto("/");
  await goTo(page, "Admin");
  await expect(page.getByRole("listitem").first()).toBeVisible();
  await checkScreen(page);

  await page.getByRole("button", { name: "Invite" }).click();
  const dialog = page.getByRole("dialog");
  await checkScreen(page);
  await dialog.getByLabel("Name").fill(name);
  await dialog.getByLabel("Email").fill("SAM@example.com");
  await dialog.getByRole("button", { name: "Invite" }).click();
  await expectTrouble(page, "already an account with this email");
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
  await leo.goto("/admin");
  await expect(leo, "not for them").toHaveURL("/");
  await leo.goto(link);
  await expectTrouble(leo, "This link was already used");
  await checkScreen(leo);
  // A newer link in the same tab changes only what comes after the #.
  await leo.goto(link.replace(/#.*/, "#newer"));
  const asked = await leo.waitForRequest("/api/invited/who");
  expect(asked.postDataJSON()).toEqual({ key: "newer" });

  await page.getByLabel("Search by name or email").fill(name.toUpperCase());
  await expect(page.getByRole("listitem")).toHaveCount(1);
  await expect(page.getByRole("listitem")).toContainText("last seen just now");
  await page.getByRole("button", { name: `Change: ${name}` }).click();
  await checkScreen(page);
  await dialog.getByLabel("Disabled").check();
  await expect(dialog.getByRole("button", { name: "Create a new link" })).toBeDisabled();
  const saved = page.waitForRequest("/api/admin/people/*");
  await dialog.getByRole("button", { name: "Save" }).click();
  expect((await saved).postDataJSON(), "only what is different").toEqual({ isOff: true });
  await expect(page.getByRole("listitem")).toContainText("disabled");
  await leo.goto("/settings");
  await expect(leo).toHaveURL(/\/login/);

  await page.getByLabel("Search by name or email").fill("nobody has this name");
  await expect(page.getByText("No people found")).toBeVisible();
});

test("what an admin changes about themselves shows everywhere at once", async ({ browser }) => {
  const { page, email } = await newPerson(browser, { isAdmin: true });
  await goTo(page, "Admin");
  await page.getByLabel("Search by name or email").fill(email);
  await expect(page.getByRole("listitem")).toHaveCount(1);
  await page.getByRole("button", { name: "Change: Ida" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Name").fill("Ida Lund");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog).toBeHidden();
  await goTo(page, "Settings");
  await expect(page.getByRole("main").getByText("Ida Lund")).toBeVisible();
});

test("a new link for somebody who lost everything", async ({ page, browser }) => {
  const { page: old, email } = await newPerson(browser);
  await page.goto("/admin");
  await page.getByLabel("Search by name or email").fill(email);
  await expect(page.getByRole("listitem")).toHaveCount(1);
  await page.getByRole("button", { name: "Change: Ida" }).click();
  await page.getByRole("button", { name: "Create a new link" }).click();
  const link = (await page.getByLabel("Link", { exact: true }).textContent())!.trim();

  const fresh = await newBrowser(browser);
  await fresh.goto(link);
  await fresh.getByLabel("New password").fill("another horse battery");
  await fresh.getByRole("button", { name: "Log in" }).click();
  await expect(fresh.getByRole("heading", { name: "My files" })).toBeVisible();
  await expect(old, "the lost device").toHaveURL("/login");
});

test("the address, and an SSO that does not answer", async ({ page }) => {
  await page.goto("/admin/server");
  await expect(page.getByText(new URL(page.url()).origin, { exact: true })).toBeVisible();
  await expect(page.getByText("http://share.example.com")).toBeVisible();
  await page.getByRole("button", { name: "Add an SSO" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByText("/api/sso/callback")).toBeVisible();
  await dialog.getByLabel("Name").fill("Home");
  await dialog.getByLabel("Issuer URL").fill("http://localhost:1/");
  await expect(dialog.getByText("Without https")).toBeVisible();
  await dialog.getByLabel("Client ID").fill("raff");
  await dialog.locator("input[type=password]").fill("secret");
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog.getByRole("alert").filter({ hasText: /./ })).toBeVisible();
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByText(/localhost:1\b/)).toBeHidden();
});

test("what Raff does in the background", async ({ page, browser }) => {
  const { page: ida } = await newPerson(browser);
  await putFiles(ida, { "torn.pdf": "%PDF-1.7 torn" });
  const tasks = page.locator("section", { hasText: "Background tasks" });
  await page.goto("/admin/server");
  await expect(tasks.getByText("could not be read")).toBeVisible();
  await checkScreen(page);
  await tasks.getByRole("button", { name: "Show" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByText("torn.pdf").first()).toBeVisible();
  await expect(
    dialog.getByText("It is damaged, or of a kind that we do not know").first(),
  ).toBeVisible();
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Try again" }).click();
  await expect(dialog).toBeHidden();

  const scanning = { left: 1, done: 0, perMinute: 0, failed: 0, trouble: "It does not answer." };
  // Long files are left, so half of the files is only a quarter of the work.
  let looking: object = {
    left: 900,
    done: 900,
    part: 0.25,
    perMinute: 60,
    secondsLeft: 45 * 60,
    failed: 0,
  };
  await page.route("/api/admin/tasks", (route) => route.fulfill({ json: { scanning, looking } }));
  const virus = tasks.getByRole("listitem").filter({ hasText: "Virus scanner" });
  await expect(virus).toContainText("1 file left");
  await expect(tasks.getByText("It does not answer.")).toBeVisible();
  await expect(tasks.getByText("900 files left · 60 per minute · 45 minutes left")).toBeVisible();
  await expect(tasks.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "25");
  await checkScreen(page);
  looking = { left: 900, done: 11, perMinute: 0.2, secondsLeft: 270_000, failed: 0 };
  await expect(tasks.getByText("less than 1 per minute · 3 days left")).toBeVisible();
  looking = { left: 900, done: 1, failed: 0 };
  await expect(tasks.getByText("900 files left · just started")).toBeVisible();
});

test("groups and shared drives", async ({ page, browser }) => {
  const { page: ida, email } = await newPerson(browser);
  const id = crypto.randomUUID().slice(0, 8);
  const dialog = page.getByRole("dialog");
  await page.goto("/admin/groups");
  await page.getByRole("button", { name: "New group" }).click();
  await checkScreen(page);
  await dialog.getByLabel("Name").fill(`Family ${id}`);
  await dialog.getByRole("button", { name: "Add", exact: true }).click();
  const group = page.getByRole("listitem").filter({ hasText: `Family ${id}` });
  await expect(group).toBeVisible();
  await checkScreen(page);
  // It opens at once, because an empty group is not worth much.
  await dialog.getByLabel("Add people").fill(email);
  await dialog.getByRole("list", { name: "People and groups found" }).getByRole("button").click();
  await expect(dialog.getByRole("button", { name: "Remove Ida" })).toBeVisible();
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Close" }).click();
  await expect(group).toContainText("1 person");

  await page.goto("/admin/drives");
  await page.getByRole("button", { name: "New shared drive" }).click();
  await dialog.getByLabel("Name").fill(`Studio ${id}`);
  await dialog.getByRole("button", { name: "Add", exact: true }).click();
  const drive = page.getByRole("listitem").filter({ hasText: `Studio ${id}` });
  await expect(drive).toBeVisible();
  await checkScreen(page);
  await select(dialog, "What they can do", "Can edit");
  await dialog.getByLabel("Add people or groups").fill(`Family ${id}`);
  await dialog.getByRole("list", { name: "People and groups found" }).getByRole("button").click();
  await expect(dialog.getByText(`Family ${id}`)).toBeVisible();
  await dialog.getByRole("button", { name: "Close" }).click();

  await goTo(ida, "Shared");
  const place = ida.getByRole("link", { name: `Studio ${id}` });
  await expect(place).toBeVisible();
  await checkScreen(ida);
  await place.click();
  await expect(ida.getByText("This folder is empty")).toBeVisible();
  await putFiles(ida, { "Logo.txt": "star" }, ida.url().split("/").pop());
  await expect(line(ida, "Logo.txt")).toBeVisible();
});

test("a group is deleted while it is open", async ({ page }) => {
  const name = `Band ${crypto.randomUUID().slice(0, 8)}`;
  const dialog = page.getByRole("dialog");
  await page.goto("/admin/groups");
  await page.getByRole("button", { name: "New group" }).click();
  await dialog.getByLabel("Name").fill(name);
  await dialog.getByRole("button", { name: "Add", exact: true }).click();
  await expect(dialog.getByText("Nobody is in this group yet")).toBeVisible();
  await dialog.getByRole("button", { name: "Delete group" }).click();
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Delete group" }).last().click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole("listitem").filter({ hasText: name })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "New group" })).toBeVisible();
});

test("a limit for one drive, and a legal hold", async ({ page, browser }) => {
  const { page: ida, email } = await newPerson(browser);
  await putFiles(ida, { "Proof.txt": "important" });
  const dialog = page.getByRole("dialog");
  await page.goto("/admin/drives");
  await page.getByLabel("Search drives and people").fill(email);
  await expect(page.getByRole("listitem")).toHaveCount(1);
  await page
    .getByRole("listitem")
    .getByRole("button", { name: /^Change/ })
    .click();
  await dialog.getByLabel("Storage limit in GB").fill("0.1");
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog).toHaveCount(0);
  await page
    .getByRole("listitem")
    .getByRole("button", { name: /^Change/ })
    .click();
  await dialog.getByRole("button", { name: "Put on hold" }).click();
  await dialog.getByLabel("Reason").fill("Tax check");
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Put on hold" }).last().click();
  await page.goto("/admin/server");
  await expect(page.getByText(/Tax check/).first()).toBeVisible();
  await checkScreen(page);

  await ida.reload();
  await choose(ida, "Proof.txt", "Move to bin");
  await goTo(ida, "Bin");
  await ida.getByRole("button", { name: "More options for Proof.txt" }).click();
  await ida.getByRole("menuitem", { name: "Delete forever" }).click();
  await ida.getByRole("dialog").getByRole("button", { name: "Delete forever" }).click();
  // For Ida it is gone, as always. Only the server still keeps it.
  await expect(ida.getByText("The bin is empty")).toBeVisible();
});
