import { randomBytes } from "node:crypto";
import { mkdir, utimes, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { expect, type TestInfo } from "@playwright/test";
import { slowNetwork } from "./network.ts";
import {
  checkScreen,
  choose,
  line,
  newPerson,
  progress,
  putFiles,
  upload,
  test,
} from "./screens.ts";

/** Files on this device, all from last Monday. What ends with a slash is an empty folder. */
async function onDevice(info: TestInfo, files: Record<string, string | Buffer>) {
  const folder = info.outputPath("device");
  for (const [path, content] of Object.entries(files)) {
    if (path.endsWith("/")) {
      await mkdir(join(folder, path), { recursive: true });
      continue;
    }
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
  await expect(page.getByText("Already there")).toBeVisible();
  await page.getByRole("button", { name: "Upload anyway" }).click();
  await expect(page.getByText("2 files uploaded")).toBeVisible();

  await onDevice(info, { "Notes.md": "something longer" });
  await upload(page, "Upload files", [...files, join(device, "New.txt")]);
  const dialog = page.getByRole("dialog", { name: "Notes.md already exists" });
  await checkScreen(page);
  await dialog.getByRole("button", { name: "Keep both" }).click();
  await expect(line(page, "Notes (2).md")).toBeVisible();
  await expect(line(page, "New.txt"), "an empty file").toBeVisible();

  await upload(page, "Upload files", files);
  await dialog.getByRole("button", { name: "Skip" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText("Nothing was uploaded")).toBeVisible();
  await expect(page.getByText("1 skipped, 1 was there already")).toBeVisible();
  await upload(page, "Upload files", files);
  await dialog.getByRole("button", { name: "Save as a new version" }).click();
  await expect(page.getByText("1 file uploaded")).toBeVisible();
  await choose(page, "Notes.md", "Versions");
  await expect(page.getByRole("dialog").getByRole("listitem")).toHaveCount(2);
  await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();
  // One of the two was there already, so there is something to read.
  await page.getByRole("region", { name: "Upload" }).getByRole("button", { name: "Close" }).click();
  await expect(page.getByRole("region", { name: "Upload" })).toHaveCount(0);
});

test("the line at the bottom is only there for what takes a while", async ({ browser }, info) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Photos/Sea.txt": "blue" });
  await page.reload();
  const bar = page.getByRole("region", { name: "Upload" });
  const device = await onDevice(info, { "Budget.txt": "twelve", "Notes.md": "old" });
  const answer = Promise.withResolvers<void>();
  await page.route(/\/folders\/.+\/files$/, async (route) => {
    await answer.promise;
    await route.continue();
  });
  await upload(page, "Upload files", [join(device, "Budget.txt"), join(device, "Notes.md")]);
  await page.waitForTimeout(200);
  await expect(bar).toHaveCount(0, { timeout: 1 });
  await expect(bar).toBeVisible();
  await checkScreen(page);
  await line(page, "Photos").getByRole("link").click();
  await expect(page.getByRole("heading", { name: "Photos", level: 1 })).toBeVisible();
  answer.resolve();
  // Somewhere else, nobody sees that they are there now.
  await expect(bar.getByText("2 files uploaded")).toBeVisible();
  await checkScreen(page);
  await bar.getByRole("button", { name: "Close" }).click();
  await expect(bar).toHaveCount(0);
});

test("files and folders dropped onto the page", async ({ browser, isMobile }, info) => {
  test.skip(isMobile, "phones cannot do that");
  const { page } = await newPerson(browser);
  const device = await onDevice(info, { "Trip/Day 1/boat.txt": "a", "Trip/plan.txt": "b" });
  await putFiles(page, { "Holidays/x.txt": "x" });
  await page.reload();
  const { x, y } = (await line(page, "Holidays").boundingBox())!;
  const mouse = await page.context().newCDPSession(page);
  const drop = async (at: { x: number; y: number }, names: string[], hint: string) => {
    const files = names.map((name) => join(device, name));
    const all = { ...at, data: { items: [], files, dragOperationsMask: 1 } };
    await mouse.send("Input.dispatchDragEvent", { type: "dragEnter", ...all });
    await mouse.send("Input.dispatchDragEvent", { type: "dragOver", ...all });
    await expect(page.getByText(hint)).toBeVisible();
    // Whoever holds the mouse still, thinks. Some browsers say nothing at all in that time.
    await page.waitForTimeout(1500);
    await expect(page.getByText(hint)).toBeVisible();
    await mouse.send("Input.dispatchDragEvent", { type: "drop", ...all });
  };
  // It goes away with the mouse, and nothing is dropped.
  const away = {
    x: x + 300,
    y: y + 20,
    data: { items: [], files: [], dragOperationsMask: 1 },
  };
  const files = {
    ...away,
    data: { ...away.data, files: [join(device, "Trip")] },
  };
  for (const type of ["dragEnter", "dragOver"] as const)
    await mouse.send("Input.dispatchDragEvent", { type, ...files });
  await expect(page.getByText("Drop to upload to Holidays")).toBeVisible();
  await page.evaluate(
    (at) => {
      const last = document.elementFromPoint(at.x, at.y)!;
      last.dispatchEvent(new DragEvent("dragleave", { bubbles: true }));
    },
    { x: x + 300, y: y + 20 },
  );
  await expect(page.getByText("Drop to upload to Holidays")).toHaveCount(0);

  await drop({ x: x + 300, y: y + 20 }, ["Trip"], "Drop to upload to Holidays");
  await expect(page.getByText("2 files uploaded")).toBeVisible();

  // Next to the list it goes into the open folder, and files and folders can come together.
  await drop({ x: x + 300, y: y + 400 }, ["Trip", "Trip/plan.txt"], "Drop to upload to My files");
  await expect(page.getByText("3 files uploaded")).toBeVisible();
  await expect(line(page, "Trip")).toBeVisible();
  await expect(line(page, "plan.txt")).toBeVisible();

  // A mail program gives a file that is in no folder.
  await page.evaluate(() => {
    const dataTransfer = new DataTransfer();
    dataTransfer.items.add(new File(["c"], "letter.txt"));
    for (const type of ["dragover", "drop"]) {
      document.body.dispatchEvent(new DragEvent(type, { dataTransfer, bubbles: true }));
    }
  });
  await expect(line(page, "letter.txt")).toBeVisible();

  for (const name of ["Holidays", "Trip", "Day 1"]) {
    await line(page, name).getByRole("link").click();
  }
  await expect(line(page, "boat.txt")).toBeVisible();
});

test("empty folders come too", async ({ browser, isMobile }, info) => {
  test.skip(isMobile, "phones cannot drop");
  const { page } = await newPerson(browser);
  await putFiles(page, { "Taken/note": "a file" });
  await page.reload();
  const device = await onDevice(info, {
    "Trip/Day 1/boat.txt": "a",
    "Trip/Day 2/Evening/": "",
    "Plans/Next year/": "",
    "note/": "",
  });
  const mouse = await page.context().newCDPSession(page);
  const drop = async (name: string, below = 300) => {
    const { x, y } = (await line(page, "Taken").boundingBox())!;
    const data = { items: [], files: [join(device, name)], dragOperationsMask: 1 };
    for (const type of ["dragEnter", "dragOver", "drop"] as const)
      await mouse.send("Input.dispatchDragEvent", { type, x: x + 300, y: y + below, data });
  };
  await drop("Trip");
  await expect(page.getByText("1 file uploaded")).toBeVisible();
  await expect(line(page, "Trip")).toBeVisible();
  const answer = Promise.withResolvers<void>();
  await page.route(/\/tree$/, (route) => answer.promise.then(() => route.continue()));
  await drop("Plans");
  await expect(page.getByText("Making 2 folders")).toBeVisible();
  answer.resolve();
  await expect(page.getByText("2 folders uploaded")).toBeVisible();
  await expect(line(page, "Plans")).toBeVisible();
  await checkScreen(page);
  await drop("Trip");
  await expect(page.getByText("Already there")).toBeVisible();
  await drop("note", 20);
  await page.getByRole("button", { name: "1 could not be uploaded" }).click();
  const why = "There is a file where this folder should be.";
  await expect(page.getByRole("dialog").getByText(why)).toBeVisible();
  await page.getByRole("dialog").getByRole("button", { name: "Close" }).first().click();

  for (const name of ["Trip", "Day 2"]) await line(page, name).getByRole("link").click();
  await expect(line(page, "Evening")).toBeVisible();
});

test("an empty folder takes files and whole folders", async ({ browser, isMobile }, info) => {
  const { page } = await newPerson(browser);
  await checkScreen(page);
  await expect(page.getByRole("main").getByRole("button", { name: "Upload files" })).toBeVisible();
  const device = await onDevice(info, { "Trip/Day 1/boat.txt": "a", "Trip/plan.txt": "b" });
  const asked = page.waitForEvent("filechooser");
  await page.getByRole("main").getByRole("button", { name: "Upload folder" }).click();
  await (await asked).setFiles(join(device, "Trip"));
  await expect(page.getByText("2 files uploaded")).toBeVisible();
  const hint = page.getByText("Your browser leaves out empty folders. Drop the folder here");
  await expect(hint, "a finger cannot drop anything").toBeVisible({ visible: !isMobile });
  await checkScreen(page);
  await line(page, "Trip").getByRole("link").click();
  await expect(line(page, "plan.txt")).toBeVisible();
  await line(page, "Day 1").getByRole("link").click();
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
  // Only after it asked twice, a few seconds apart.
  const bar = page.getByRole("region", { name: "Upload" });
  await expect(bar.getByText("Offline")).toBeVisible({ timeout: 15_000 });
  expect(await progress(page)(), "what is there still counts").toBeGreaterThan(30);
  await checkScreen(page);
  // By now it tries again only every few seconds.
  const next = page.waitForRequest((request) => request.method() === "PATCH", { timeout: 15_000 });
  network.comesBack();
  const { "upload-offset": offset } = (await next).headers();
  expect(Number(offset), "not from the beginning").toBeGreaterThan(1e6);
  await page.getByRole("button", { name: "Pause upload" }).click();
  await expect(page.getByText("Paused")).toBeVisible();
  expect(await progress(page)(), "what is there still counts").toBeGreaterThan(10);
  await page.getByRole("button", { name: "Continue upload" }).click();
  await expect(page.getByText("1 file uploaded")).toBeVisible({ timeout: 15_000 });

  const id = await line(page, "Film.bin").getAttribute("data-id");
  const saved = await page.request.get(`/api/files/${id}/content`);
  expect(content.equals(await saved.body()), "every byte").toBe(true);
});

test("a connection that got stuck is left behind", async ({ browser }, info) => {
  const { page } = await newPerson(browser);
  using network = await slowNetwork(40e6);
  await page.goto(network.url);
  network.getsStuck();
  const files = { "a.bin": randomBytes(7_900_000), "b.bin": randomBytes(7_900_000) };
  const device = await onDevice(info, files);
  await upload(page, "Upload files", [join(device, "a.bin"), join(device, "b.bin")]);
  await expect(page.getByText("1 of 2 uploaded")).toBeVisible();
  await expect(page.getByText("2 files uploaded")).toBeVisible({ timeout: 15_000 });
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

test("how much, how fast and how long", async ({ browser }, info) => {
  const { page: before } = await newPerson(browser);
  using network = await slowNetwork(8e6);
  await before.goto(network.url);
  const device = await onDevice(info, { "Film.bin": randomBytes(24_000_000) });
  await upload(before, "Upload files", join(device, "Film.bin"));
  await expect.poll(progress(before)).toBeGreaterThan(60);
  await before.close();

  const page = await before.context().newPage();
  await page.goto(network.url);
  network.becomes(1.5e6);
  await upload(page, "Upload files", join(device, "Film.bin"));
  await expect(page.getByText(/^\d+(\.\d+)? MB of 24 MB$/)).toBeVisible();
  const speed = await page.getByText(/^[\d.]+ [kM]B\/s$/).textContent();
  expect(speed, "without what was there already").not.toMatch(/^([4-9]|\d\d+)(\.\d+)? MB/);
  await expect(page.getByText(/seconds left$/)).toBeVisible();
  await checkScreen(page);
});

test("a file that is gone, and no room left", async ({ browser }, info) => {
  const { page } = await newPerson(browser);
  const device = await onDevice(info, { "One.txt": "one", "Two.txt": "two" });
  const files = ["One.txt", "Two.txt"].map((name) => join(device, name));
  await page.route("/api/folders/*/files", (route) =>
    route.fulfill({ status: 507, json: { message: "There is no room left." } }),
  );
  await upload(page, "Upload files", files);
  await expect(page.getByText("Nothing was uploaded")).toBeVisible();
  await expect.poll(progress(page)).toBe(0);
  const failed = page.getByRole("button", { name: "2 could not be uploaded" });
  await failed.click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByText("There is no room left.")).toHaveCount(2);
  await checkScreen(page);
  await page.unroute("/api/folders/*/files");
  await dialog.getByRole("button", { name: "Try again" }).click();
  await expect(page.getByText("2 files uploaded")).toBeVisible();
});

test("more files while the first question is still on its way", async ({ browser }, info) => {
  const { page } = await newPerson(browser);
  const device = await onDevice(info, { "One.txt": "one", "Two.txt": "two" });
  await putFiles(page, { "One.txt": "before", "Two.txt": "before" });
  await page.reload();
  const { promise: wait, resolve: release } = Promise.withResolvers<void>();
  await page.route("**/compare", async (route) => {
    await wait;
    await route.continue();
  });
  await upload(page, "Upload files", join(device, "One.txt"));
  await upload(page, "Upload files", join(device, "Two.txt"));
  release();
  const title = page.getByRole("heading", { name: /already exists/ });
  await expect(title).toBeVisible();
  const [first] = await title.allTextContents();
  await page.getByRole("button", { name: "Save as a new version" }).click();
  await expect(title).toHaveText(first!.startsWith("One") ? /^Two/ : /^One/);
  await page.getByRole("button", { name: "Save as a new version" }).click();
  await expect(page.getByText("2 files uploaded")).toBeVisible();
  await line(page, "One.txt").getByRole("link").click();
  await expect(page.getByRole("dialog").getByText("one", { exact: true })).toBeVisible();
});

test("big files: twins, and one that was deleted", async ({ browser }, info) => {
  const { page } = await newPerson(browser);
  const [one, other] = [randomBytes(9_000_000), randomBytes(9_000_000)];
  const device = await onDevice(info, { "a/Big.bin": one, "b/Big.bin": other });
  // For example from the results of a search on this device.
  const both = ["a/Big.bin", "b/Big.bin"].map((name) => join(device, name));
  await upload(page, "Upload files", both);
  await expect(page.getByText("2 files uploaded")).toBeVisible();
  const saved: Buffer[] = [];
  for (const name of ["Big.bin", "Big (2).bin"]) {
    const id = await line(page, name).getAttribute("data-id");
    saved.push(await (await page.request.get(`/api/files/${id}/content`)).body());
  }
  for (const content of [one, other]) {
    expect(
      saved.some((it) => it.equals(content)),
      "both, and every byte",
    ).toBe(true);
  }

  // The page never hears that it is finished. Later the file is deleted, and comes again.
  await page.route("**/api/uploads/*", async (route) => {
    await route.fetch();
    await route.abort();
  });
  await onDevice(info, { "Film.bin": one });
  await upload(page, "Upload files", join(device, "Film.bin"));
  await expect(line(page, "Film.bin")).toBeVisible({ timeout: 15_000 });
  await page.unroute("**/api/uploads/*");
  await page.reload();
  await choose(page, "Film.bin", "Move to bin");
  await expect(line(page, "Film.bin")).toHaveCount(0);
  await upload(page, "Upload files", join(device, "Film.bin"));
  await expect(page.getByText("1 file uploaded")).toBeVisible();
  await expect(line(page, "Film.bin")).toBeVisible();
});

test("a cancelled upload leaves nothing on the server", async ({ browser }, info) => {
  const { page } = await newPerson(browser);
  using network = await slowNetwork(4e6);
  await page.goto(network.url);
  const device = await onDevice(info, { "Film.bin": randomBytes(24_000_000) });
  const begun = page.waitForResponse((answer) => answer.url().endsWith("/uploads"));
  await upload(page, "Upload files", join(device, "Film.bin"));
  const address = (await begun).headers()["location"]!;
  await expect.poll(progress(page)).toBeGreaterThan(20);
  await page.getByRole("button", { name: "Cancel upload" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Cancel upload" }).click();
  await expect(page.getByRole("region", { name: "Upload" })).toHaveCount(0);
  await expect.poll(async () => (await page.request.get(address)).status()).toBe(404);
});
