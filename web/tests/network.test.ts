import { expect } from "@playwright/test";
import { checkScreen, newPerson, test } from "./screens.ts";

test("a program opens the files, until it is removed", async ({ browser, playwright }) => {
  const { page, email } = await newPerson(browser);
  await page.goto("/settings#programs");
  await page.getByRole("button", { name: "Connect a computer or program" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByText("has no https")).toBeVisible();
  await expect(dialog.getByLabel("Name")).toHaveValue(/^(Files on .+)?$/);
  await dialog.getByLabel("Name").fill("Files on my laptop");
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Continue" }).click();

  // Each system has its own way, and Linux its own word for the address.
  const own = `//${new URL(page.url()).host}/dav`;
  await dialog.getByText("Windows", { exact: true }).click();
  await expect(dialog.getByText("Map network drive")).toBeVisible();
  await expect(dialog.getByText("has no https")).toBeVisible();
  await expect(dialog.getByLabel("Address", { exact: true })).toHaveText(`http:${own}`);
  await dialog.getByText("Linux", { exact: true }).click();
  await expect(dialog.getByLabel("Address for GNOME", { exact: true })).toHaveText(`dav:${own}`);
  await expect(dialog.getByLabel("Address for Dolphin (KDE)", { exact: true })).toHaveText(
    `webdav:${own}`,
  );
  await expect(dialog.getByLabel("Email", { exact: true })).toHaveText(email);
  await checkScreen(page);
  const password = (await dialog.getByLabel("Password", { exact: true }).textContent())!.trim();
  await dialog.getByRole("button", { name: "Done" }).click();
  await expect(page.getByText("Not used yet")).toBeVisible();

  const program = await playwright.request.newContext({
    baseURL: page.url(),
    httpCredentials: { username: email, password, send: "always" },
  });
  const file = "/dav/My%20files/hello.txt";
  expect((await program.put(file, { data: "hello" })).status()).toBe(201);
  await page.goto("/");
  await expect(page.getByText("hello.txt")).toBeVisible();

  await page.goto("/settings#devices");
  await expect(page.getByText("Not used yet")).toHaveCount(0);
  await page.getByRole("button", { name: "Remove: Files on my laptop" }).click();
  const sure = page.getByRole("dialog", { name: "Remove Files on my laptop?" });
  await checkScreen(page);
  await sure.getByRole("button", { name: "Remove" }).click();
  await expect(sure).toBeHidden();
  await expect(page.getByText("Files on my laptop")).toHaveCount(0);
  expect((await program.get(file)).status()).toBe(401);
});
