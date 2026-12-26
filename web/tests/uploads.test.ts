import { randomBytes } from "node:crypto";
import { mkdir, utimes, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { expect, test, type TestInfo } from "@playwright/test";
import { slowNetwork } from "./network.ts";
import { checkScreen, choose, line, newPerson, progress, putFiles, upload } from "./screens.ts";

/** Files on this device, all from last Monday. */
async function onDevice(info: TestInfo, files: Record<string, string | Buffer>) {
  const folder = info.outputPath("device");
  for (const [path, content] of Object.entries(files)) {
    await mkdir(dirname(join(folder, path)), { recursive: true });
    await writeFile(join(folder, path), content);
    await utimes(join(folder, path), 1_790_000_000, 1_790_000_000);
  }
  return folder;
}

test("files, and what happens if a name is taken", async ({ browser }, info) => {
  const { page } = await newPerson(browser);
  const device = await onDevice(info, { "Budget.txt": "twelve", "Notes.md": "old", "New.txt": "" });
  const files = ["Budget.txt", "Notes.md"].map((name) => join(device, name));
  await upload(page, "Upload files", files);
  await expect(page.getByText("2 files uploaded")).toBeVisible();
  await expect(line(page, "Notes.md"), "without loading it again").toBeVisible();
  await checkScreen(page);

  await upload(page, "Upload files", files);
  await expect(page.getByText("Everything was there already")).toBeVisible();

  await onDevice(info, { "Notes.md": "something longer" });
  await upload(page, "Upload files", [...files, join(device, "New.txt")]);
  const dialog = page.getByRole("dialog", { name: "1 file has the same name" });
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Keep both" }).click();
  await expect(line(page, "Notes (2).md")).toBeVisible();
  await expect(line(page, "New.txt"), "an empty file").toBeVisible();

  await upload(page, "Upload files", files);
  await dialog.getByRole("button", { name: "Skip them" }).click();
  await expect(dialog).toHaveCount(0);
  await upload(page, "Upload files", files);
  await dialog.getByRole("button", { name: "Save as a new version" }).click();
  await expect(page.getByText("1 file uploaded")).toBeVisible();
  await choose(page, "Notes.md", "Versions");
  await expect(page.getByRole("dialog").getByRole("listitem")).toHaveCount(2);
  await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();
  await page.getByRole("region", { name: "Upload" }).getByRole("button", { name: "Close" }).click();
  await expect(page.getByRole("region", { name: "Upload" })).toHaveCount(0);
});

test("a folder dropped onto the page", async ({ browser, isMobile }, info) => {
  test.skip(isMobile, "phones cannot do that");
  const { page } = await newPerson(browser);
  const device = await onDevice(info, { "Trip/Day 1/boat.txt": "a", "Trip/plan.txt": "b" });
  await putFiles(page, { "Holidays/x.txt": "x" });
  await page.reload();
  const { x, y } = (await line(page, "Holidays").boundingBox())!;
  const mouse = await page.context().newCDPSession(page);
  const data = { items: [], files: [join(device, "Trip")], dragOperationsMask: 1 };
  const at = { x: x + 300, y: y + 20, data };
  await mouse.send("Input.dispatchDragEvent", { type: "dragEnter", ...at });
  await mouse.send("Input.dispatchDragEvent", { type: "dragOver", ...at });
  await expect(page.getByText("Drop to upload to Holidays")).toBeVisible();
  await mouse.send("Input.dispatchDragEvent", { type: "drop", ...at });
  await expect(page.getByText("2 files uploaded")).toBeVisible();
  for (const name of ["Holidays", "Trip", "Day 1"]) {
    await line(page, name).getByRole("link").click();
  }
  await expect(line(page, "boat.txt")).toBeVisible();
});

test("without a connection it waits, and goes on by itself", async ({ browser }, info) => {
  const { page } = await newPerson(browser);
  using network = await slowNetwork(8e6);
  await page.goto(network.url);
  const content = randomBytes(24_000_000);
  const device = await onDevice(info, { "Film.bin": content });
  await upload(page, "Upload files", join(device, "Film.bin"));
  await expect.poll(progress(page)).toBeGreaterThan(30);
  network.breaks();
  await expect(page.getByText("Offline", { exact: true })).toBeVisible();
  await expect(page.getByText("Raff goes on by itself")).toBeVisible();
  await checkScreen(page);
  const next = page.waitForRequest((request) => request.method() === "PATCH");
  network.comesBack();
  const { "upload-offset": offset } = (await next).headers();
  expect(Number(offset), "not from the beginning").toBeGreaterThan(1e6);
  await page.getByRole("button", { name: "Pause upload" }).click();
  await expect(page.getByText("Paused")).toBeVisible();
  await page.getByRole("button", { name: "Continue upload" }).click();
  await expect(page.getByText("1 file uploaded")).toBeVisible({ timeout: 15_000 });

  const id = await line(page, "Film.bin").getAttribute("data-id");
  const saved = await page.request.get(`/api/files/${id}/content`);
  expect(content.equals(await saved.body()), "every byte").toBe(true);
});

test("after closing the page, only what is missing", async ({ browser }, info) => {
  const { page: before } = await newPerson(browser);
  using network = await slowNetwork(8e6);
  await before.goto(network.url);
  const small = Array.from({ length: 400 }, (_, n) => [`Many/${n}.txt`, `file ${n}`]);
  const big = { "Many/Big.bin": randomBytes(24_000_000) };
  const device = await onDevice(info, { ...Object.fromEntries(small), ...big });
  let bundles = 0;
  // Only the first hundred arrive.
  await before.route("**/api/folders/*/files", (route) =>
    ++bundles === 1 ? route.continue() : route.abort(),
  );
  await upload(before, "Upload folder", join(device, "Many"));
  await expect.poll(progress(before)).toBeGreaterThan(30);
  await before.close();

  const page = await before.context().newPage();
  await page.goto(network.url);
  let [sent, offset] = [0, 0];
  page.on("request", (request) => {
    if (request.method() === "PATCH") offset ||= Number(request.headers()["upload-offset"]);
  });
  page.on("response", async (answer) => {
    if (!answer.url().endsWith("/files")) return;
    const { length } = await answer.json();
    sent += length;
  });
  await upload(page, "Upload folder", join(device, "Many"));
  await expect(page.getByText(/files uploaded/)).toBeVisible({ timeout: 15_000 });
  await expect.poll(() => sent).toBe(300);
  expect(offset, "the big one goes on too").toBeGreaterThan(1e6);
  await line(page, "Many").getByRole("link").click();
  await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "401");
});

test("a file that is gone, and no room left", async ({ browser }, info) => {
  const { page } = await newPerson(browser);
  const device = await onDevice(info, { "One.txt": "one", "Two.txt": "two" });
  const files = ["One.txt", "Two.txt"].map((name) => join(device, name));
  await page.route("/api/folders/*/files", (route) =>
    route.fulfill({ status: 507, json: { message: "There is no room left." } }),
  );
  await upload(page, "Upload files", files);
  const failed = page.getByRole("button", { name: "2 files could not be uploaded" });
  await failed.click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByText("There is no room left.")).toHaveCount(2);
  await checkScreen(page);
  await page.unroute("/api/folders/*/files");
  await dialog.getByRole("button", { name: "Try again" }).click();
  await expect(page.getByText("2 files uploaded")).toBeVisible();
});
