import { expect } from "@playwright/test";
import { checkScreen, choose, goTo, line, newPerson, putFiles, test } from "./screens.ts";

test("what takes the space", async ({ browser, isMobile }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    "Films/Holiday.bin": "h".repeat(400_000),
    "Films/Party.bin": "p".repeat(100_000),
    "Plan.txt": "one",
    "Old.bin": "o".repeat(50_000),
  });
  await page.goto("/");
  await choose(page, "Old.bin", "Move to bin");
  await expect(line(page, "Old.bin")).toHaveCount(0);

  await goTo(page, "Settings");
  await page.getByRole("link", { name: "Show" }).click();
  await expect(page.getByRole("heading", { name: "Storage", exact: true })).toBeVisible();
  const parts = page.getByRole("region", { name: "What takes the space" });
  await expect(parts.getByRole("heading")).toContainText("551 kB used");
  await expect(parts.getByRole("listitem").filter({ hasText: "Recycle bin" })).toContainText(
    "50 kB",
  );
  const lines = page.getByRole("row");
  await expect(lines).toHaveCount(3);
  await expect(lines.first()).toContainText("Holiday.bin");
  await checkScreen(page);

  await page.getByText("Folders", { exact: true }).click();
  await expect(lines).toHaveCount(1);
  await expect(lines).toContainText("500 kB");
  if (!isMobile) {
    await line(page, "Films").click({ position: { x: 400, y: 20 } });
    await expect(page.getByRole("complementary", { name: "Details" })).toContainText("500 kB");
    await page.keyboard.press("Escape");
  }

  // Nobody has to look for the way to more room.
  await page.getByText("Files", { exact: true }).last().click();
  await choose(page, "Holiday.bin", "Move to bin");
  await expect(lines).toHaveCount(2);
  await expect(parts.getByRole("listitem").filter({ hasText: "Recycle bin" })).toContainText(
    "450 kB",
  );
  await parts.getByRole("link", { name: "Recycle bin" }).click();
  await expect(lines).toHaveCount(2);
});
