import { createHash } from "node:crypto";
import { expect } from "@playwright/test";
import { checkScreen, logIn, person, test } from "./screens.ts";

test.use({ storageState: { cookies: [], origins: [] } });

const secret = "only the app knows this";
const asked = createHash("sha256").update(secret).digest("base64url");

test("the app on a phone is let in after the login", async ({ page, request }) => {
  // The first question of the browser when a page wants to open an app: where to?
  const left: string[] = [];
  const session = await page.context().newCDPSession(page);
  await session.send("Page.enable");
  session.on("Page.frameRequestedNavigation", ({ url }) => left.push(url));

  await page.goto(`/app?secret=${asked}&phone=Pixel+9`);
  await expect(page).toHaveURL(/\/login/);
  await logIn(page);
  await expect(page.getByRole("heading", { name: "Log in on this phone?" })).toBeVisible();
  for (const text of [person.name, person.email, "Pixel 9"])
    await expect(page.getByText(text, { exact: true })).toBeVisible();
  await checkScreen(page);

  await page.getByRole("button", { name: "Log in", exact: true }).click();
  await expect(page.getByRole("button", { name: "Back to the app" })).toBeVisible();
  await checkScreen(page);
  await expect.poll(() => left.at(-1)).toMatch(/^app\.raffdrive:\/login\?code=/);

  const code = new URL(left.at(-1)!).searchParams.get("code");
  const answer = await request.post("/api/app/login", { data: { code, secret } });
  const headers = { authorization: `Bearer ${(await answer.json()).key}` };
  const devices = await (await request.get("/api/devices", { headers })).json();
  expect(devices).toContainEqual(expect.objectContaining({ name: "Pixel 9", current: true }));
});

test("with another account, and without the app", async ({ page }) => {
  await page.goto(`/login?to=${encodeURIComponent(`/app?secret=${asked}`)}`);
  await logIn(page);
  await page.getByRole("button", { name: "Use another account" }).click();
  await expect(page).toHaveURL(/\/login\?another&to=/);

  await logIn(page);
  await expect(page.getByRole("heading", { name: "Log in on this phone?" })).toBeVisible();
  await page.goto("/app");
  await expect(page.getByText("Open the Raff app on your phone")).toBeVisible();
  await checkScreen(page);
});

test("the app asks who it is before something important", async ({ page, request }) => {
  const left: string[] = [];
  const session = await page.context().newCDPSession(page);
  await session.send("Page.enable");
  session.on("Page.frameRequestedNavigation", ({ url }) => left.push(url));

  await page.goto(`/app?secret=${asked}&phone=Pixel+9&prove=somebody-else`);
  await expect(page.getByRole("heading", { name: "Confirm it's you" })).toBeVisible();
  await logIn(page);
  await expect(page.getByText("Somebody else is logged in here")).toBeVisible();
  await expect(page.getByRole("button", { name: "Continue" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Use another account" })).toBeVisible();

  const { me } = await (await page.request.get("/api/start")).json();
  await page.goto(`/app?secret=${asked}&phone=Pixel+9&prove=${me.id}`);
  await expect(page.getByRole("heading", { name: "Confirm it's you" })).toBeVisible();
  await expect(page.getByText(person.email, { exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: "Use another account" })).toHaveCount(0);
  await checkScreen(page);
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByRole("button", { name: "Back to the app" })).toBeVisible();
  await expect.poll(() => left.at(-1)).toMatch(/^app\.raffdrive:\/login\?code=/);
  // The code only proves something. Nobody logs in with it.
  const code = new URL(left.at(-1)!).searchParams.get("code");
  expect((await request.post("/api/app/login", { data: { code, secret } })).ok()).toBe(false);
});
