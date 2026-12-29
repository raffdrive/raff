import { expect } from "@playwright/test";
import { checkScreen, expectTrouble, logIn, newPerson, setHidden, test } from "./screens.ts";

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
  await expect(page.getByRole("heading", { name: "Can't reach Raff" })).toBeVisible();
  await checkScreen(page);

  await page.unroute("/api/start");
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(page).toHaveURL(/\/login/);
});

test("an address that does not exist", async ({ page }) => {
  await page.goto("/nothing/here");
  await expect(page.getByRole("heading", { name: "Page not found" })).toBeVisible();
  await checkScreen(page);
});

test("an old page out of the memory of the browser is loaded anew", async ({ browser }) => {
  // Back after a log-out would show the person again. The small browser of the tests has no such
  // memory, so it only hears what a real one says.
  const { page } = await newPerson(browser);
  await page.waitForLoadState("networkidle"); // or what is loaded ahead finds out first
  await setHidden(page, true);
  await page.context().clearCookies();
  await page.evaluate(() => {
    const shown = new PageTransitionEvent("pageshow", { persisted: true });
    setTimeout(() => window.dispatchEvent(shown)); // later, because the page is gone right after it
  });
  await expect(page).toHaveURL(/\/login/);
});

test("somebody logs out in another tab, and nobody learns what they saw", async ({ browser }) => {
  const { page, email } = await newPerson(browser);
  await page.goto("/settings");
  await expect(page.getByText(email)).toBeVisible();
  await page.waitForLoadState("networkidle");
  await setHidden(page, true);
  await page.request.post("/api/logout", { headers: { origin: new URL(page.url()).origin } });
  // Somebody looks at the first tab again.
  await setHidden(page, false);
  await expect(page).toHaveURL("/login");
});

test("somebody else logs in, in another tab", async ({ browser }) => {
  const { page, email } = await newPerson(browser);
  await page.goto("/settings");
  await expect(page.getByText(email)).toBeVisible();
  await setHidden(page, true);
  const other = await page.context().newPage();
  await other.goto("/settings");
  await other.getByRole("button", { name: "Log out", exact: true }).click();
  await expect(other).toHaveURL("/login");
  await logIn(other);
  await expect(other).toHaveURL("/");
  // Somebody looks at the first tab again.
  await setHidden(page, false);
  await expect(page.getByText("sam@example.com")).toBeVisible();
  await expect(page.getByText(email)).toBeHidden();
});

test("a field says itself what is wrong with it", async ({ page }) => {
  await page.goto("/login");
  const email = page.getByLabel("Email");
  await page.getByRole("button", { name: "Log in" }).click();
  await expect(email).toHaveAccessibleDescription("Please fill this in");
  await expect(email).toBeFocused();
  await checkScreen(page);
  await email.fill("sam");
  await expect(email).toHaveAccessibleDescription("");
  await page.keyboard.press("Enter");
  await expect(email).toHaveAccessibleDescription("This is not an email address");
});
