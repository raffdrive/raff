import { expect } from "@playwright/test";
import { checkScreen, line, newPerson, putFiles, share, test } from "./screens.ts";

test("the bell tells when somebody shares something", async ({ browser }) => {
  const [{ page: ida }, { page: leo, email }] = [
    await newPerson(browser),
    await newPerson(browser),
  ];
  await ida.goto("/");
  await leo.goto("/");
  const bell = leo.getByRole("link", { name: /^Notifications/ });
  await expect(bell).toHaveAccessibleName("Notifications");
  await putFiles(ida, { "Trip/Plan.txt": "to the sea", "Boat.txt": "white" });
  await ida.reload();
  await share(ida, "Trip", email, "Can view");

  // It comes by itself.
  await expect(bell).toHaveAccessibleName("Notifications, 1 new");
  await checkScreen(leo);
  await bell.click();
  await expect(leo.getByRole("heading", { name: "Notifications" })).toBeVisible();
  const news = leo.getByRole("link", { name: "shared “Trip” with you" });
  await expect(news).toContainText("New");
  await checkScreen(leo);
  await news.click();
  await expect(line(leo, "Plan.txt")).toBeVisible();

  // Whoever saw it once has no number any more, and it does not look new the next time.
  await leo.goto("/notifications");
  await expect(news).toBeVisible();
  await expect(news).not.toContainText("New");
  await leo.goto("/");
  await expect(bell).toHaveAccessibleName("Notifications");

  // What is closed again is gone.
  const closed = ida.waitForResponse((it) => it.request().method() === "DELETE");
  await ida.getByRole("dialog").getByRole("button", { name: "Remove Ida" }).click();
  await closed;
  await leo.goto("/notifications");
  await expect(leo.getByText("Nothing new")).toBeVisible();
  await checkScreen(leo);
});
