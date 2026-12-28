import { existsSync, readFileSync } from "node:fs";
import { expect, type Locator, type Page, test } from "@playwright/test";
import { checkScreen, choose, line, newBrowser, newPerson, putFiles } from "./screens.ts";

// The browser of the tests knows none of the usual films. This one does, where it is installed.
const hasChrome = existsSync("/opt/google/chrome/chrome");
test.use({ channel: hasChrome ? "chrome" : undefined });
test.skip(!hasChrome, "only with Google Chrome");

const read = (name: string) => readFileSync(new URL(`files/${name}`, import.meta.url));
/** 90 seconds, first red and then blue, with a tone. No browser plays this kind by itself. */
const old = read("old.avi");
/** Every browser shows the picture of this one, but almost none knows its sound. */
const theatre = read("theatre.mkv");

const film = (page: Page) => page.getByRole("dialog").locator("video, audio");
const press = (page: Page, name: string) =>
  page.getByRole("dialog").getByRole("button", { name, exact: true }).last().click();
const now = (media: Locator) => media.evaluate((it: HTMLMediaElement) => it.currentTime);

/** Opens it and lets it run. Without sound, because a computer without a loudspeaker is slow then. */
async function start(page: Page, name: string) {
  // A link to one file leads right to it.
  if (!(await page.getByRole("dialog").isVisible()))
    await line(page, name).getByRole("link").click();
  await film(page).evaluate((it: HTMLMediaElement) => (it.muted = true));
  await press(page, "Play");
  await expect.poll(() => now(film(page))).toBeGreaterThan(0.3);
}

/** Which colour somebody sees in the middle. */
const colour = (media: Locator) =>
  media.evaluate((it: HTMLVideoElement) => {
    const paper = new OffscreenCanvas(1, 1).getContext("2d")!;
    paper.drawImage(it, 0, 0, 1, 1);
    const [red = 0, , blue = 0] = paper.getImageData(0, 0, 1, 1).data;
    return red > 200 && blue < 50 ? "red" : blue > 200 && red < 50 ? "blue" : `${red} ${blue}`;
  });

test("an old film plays, also from the middle on", async ({ browser, isMobile }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "old.avi": old });
  await page.reload();
  // Losing the connection for a moment changes nothing.
  await page.route(/\/film\?/, (route) => route.abort(), { times: 1 });
  await start(page, "old.avi");
  expect(await film(page).evaluate((it: HTMLMediaElement) => it.duration)).toBeCloseTo(90.5, 1);
  expect(await colour(film(page))).toBe("red");

  const time = page.getByRole("dialog").locator("media-time-slider");
  await expect(async () => {
    const { width, height } = (await time.boundingBox())!;
    const position = { x: width * 0.8, y: height / 2 };
    await (isMobile ? time.tap({ position }) : time.click({ position }));
    expect(await now(film(page))).toBeGreaterThan(65);
  }).toPass();
  const there = await now(film(page));
  await expect.poll(() => now(film(page))).toBeGreaterThan(there + 0.3);
  expect(await colour(film(page))).toBe("blue");
  await page.getByRole("dialog").getByRole("slider").first().focus();
  await page.keyboard.press("Home");
  await expect.poll(() => now(film(page))).toBeLessThan(5);
  await expect.poll(() => colour(film(page))).toBe("red");
  await press(page, "Pause");
  await checkScreen(page);
});

test("a film goes on where the connection broke", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "old.avi": old });
  await page.reload();
  await start(page, "old.avi");
  const dialog = page.getByRole("dialog");
  const jump = (second: number) =>
    film(page).evaluate((it: HTMLMediaElement, at) => (it.currentTime = at), second);

  // For a short time. It says so, and goes on by itself.
  await page.context().setOffline(true);
  await jump(80);
  await expect(dialog.getByText("Can't reach Raff right now")).toBeVisible();
  await page.context().setOffline(false);
  await expect.poll(() => colour(film(page))).toBe("blue");
  await expect(dialog.getByText("Can't reach Raff right now")).toHaveCount(0);

  // Or until somebody presses the button.
  await page.reload();
  await start(page, "old.avi");
  await page.route(/\/film\?/, (route) => route.fulfill({ status: 503, json: {} }));
  await jump(80);
  await expect(dialog.getByRole("button", { name: "Try again" })).toBeVisible();
  await page.unroute(/\/film\?/);
  await press(page, "Try again");
  await expect.poll(() => now(film(page))).toBeGreaterThan(75);
  await expect(film(page), "it played before").toHaveJSProperty("paused", false);
});

test("nothing happens to a film before somebody wants to see it", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    "blind.mkv": read("blind.mkv"),
    "late.mkv": read("late.mkv"),
    "theatre.mkv": theatre,
  });
  await page.reload();
  // Its sound begins after four seconds. Some browsers would begin there.
  await line(page, "late.mkv").getByRole("link").click();
  await expect.poll(() => now(film(page))).toBe(0);
  await film(page).evaluate((it: HTMLMediaElement) => (it.muted = true));
  await press(page, "Play");
  await expect.poll(() => now(film(page))).toBeGreaterThan(0.3);
  expect(await now(film(page)), "it did not leave out the beginning").toBeLessThan(3);

  // Here the picture begins after three seconds. It does not wait for ever.
  await page.keyboard.press("Escape");
  await start(page, "blind.mkv");
  await expect.poll(() => now(film(page))).toBeGreaterThan(3.3);

  // Whoever goes on does not leave a question behind.
  const asked = page.waitForRequest(/\/film\?/);
  await page.route(/\/film\?/, () => undefined);
  await page.keyboard.press("Escape");
  await line(page, "theatre.mkv").getByRole("link").click();
  await film(page).evaluate((it: HTMLMediaElement) => (it.muted = true));
  await press(page, "Play");
  const question = await asked;
  const gone = page.waitForEvent("requestfailed", (it) => it === question);
  await page.keyboard.press("Escape");
  await gone;
});

test("a film with a sound that no browser knows is not silent", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "theatre.mkv": theatre });
  await page.reload();
  await start(page, "theatre.mkv");
  await expect
    .poll(() => film(page).evaluate((it) => Reflect.get(it, "webkitAudioDecodedByteCount")))
    .toBeGreaterThan(0);
  await expect(film(page), "it goes on to the end").toHaveJSProperty("ended", true);
});

test("a song shows its buttons all the time", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Song.ac3": read("song.ac3") });
  await page.reload();
  await start(page, "Song.ac3");
  await checkScreen(page);
  const size = page.viewportSize()!;
  await page.setViewportSize({ width: 800, height: 340 }); // a phone held sideways
  const button = page.getByRole("dialog").getByRole("button", { name: "Pause", exact: true });
  await expect(button).toBeInViewport({ ratio: 1 });
  await page.setViewportSize(size);
  await press(page, "Pause");
  await expect(film(page)).toHaveJSProperty("paused", true);
});

test("a film listens to keys and fingers", async ({ browser, isMobile }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "a.txt": "before it", "old.avi": old });
  await page.reload();
  await start(page, "old.avi");
  if (isMobile) {
    const { width } = page.viewportSize()!;
    const twice = async (x: number) => {
      await page.touchscreen.tap(x, 300);
      await page.touchscreen.tap(x, 300);
    };
    await twice(width - 40);
    await expect.poll(() => now(film(page))).toBeGreaterThan(10);
    await twice(40);
    await expect.poll(() => now(film(page))).toBeLessThan(9);
    return;
  }
  const inside = page.getByRole("dialog").locator("media-container");
  await inside.click({ position: { x: 300, y: 100 } });
  await expect(film(page), "a click").toHaveJSProperty("paused", true);
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => now(film(page))).toBeGreaterThan(10);
  await page.keyboard.press("Space");
  await expect(film(page)).toHaveJSProperty("paused", false);
  await page.keyboard.press("m");
  await expect(film(page)).toHaveJSProperty("muted", false);
  await page.keyboard.press("f");
  await expect(inside).toHaveCSS("width", `${page.viewportSize()!.width}px`);
  expect(await page.evaluate(() => document.fullscreenElement?.localName)).toBe("media-container");
  await page.keyboard.press("f");
  // Until somebody is in the film, the arrows go to the next file.
  await page.keyboard.press("Escape");
  await line(page, "old.avi").getByRole("link").click();
  await page.keyboard.press("ArrowLeft");
  await expect(page.getByRole("dialog")).toHaveAccessibleName("a.txt");
});

test("everybody with the link sees the film", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "old.avi": old });
  await page.reload();
  await choose(page, "old.avi", "Share");
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "Create a link" }).click();
  const address = await dialog.getByLabel("Public link", { exact: true }).textContent();
  const visitor = await newBrowser(browser);
  await visitor.goto(address!.trim());
  await expect(visitor.getByRole("dialog")).toBeVisible();
  await start(visitor, "old.avi");
});

test("somebody hears why a film does not play", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "old.avi": old, "torn.avi": old.subarray(0, 400) });
  await page.reload();
  const message = "Many people watch films right now.";
  await page.route(/\/film\?/, (route) => route.fulfill({ status: 503, json: { message } }));
  await line(page, "old.avi").getByRole("link").click();
  await expect(page.getByRole("dialog").getByText(message)).toBeVisible();
  await page.unroute(/\/film\?/);
  await press(page, "Try again");
  await expect(film(page)).toHaveJSProperty("readyState", 4);
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("dialog").getByText("This file is damaged")).toBeVisible();
});

test("the time line shows what happens there", async ({ browser, isMobile }) => {
  test.skip(isMobile, "needs a mouse");
  const { page } = await newPerson(browser);
  await putFiles(page, { "old.avi": old });
  await page.reload();
  await start(page, "old.avi");
  await press(page, "Pause");
  const time = page.getByRole("dialog").locator("media-time-slider");
  const moment = page.getByRole("dialog").locator("media-slider-thumbnail");
  const shape = await film(page).evaluate((it: HTMLVideoElement) => it.videoWidth / it.videoHeight);
  /** What stands above the line, there. The first half is red. */
  const at = async (part: number) => {
    const { width, height } = (await time.boundingBox())!;
    await time.hover({ position: { x: width * part, y: height / 2 } });
    await expect(moment).toBeVisible();
    // It is a cut-out of one big picture, moved to the right place.
    const box = (await moment.boundingBox())!;
    expect(box.width / box.height).toBeCloseTo(shape, 1);
    const cut = { x: box.x + box.width / 2, y: box.y + box.height / 2, width: 1, height: 1 };
    const png = [...(await page.screenshot({ clip: cut }))];
    return page.evaluate(async (data) => {
      const bitmap = await createImageBitmap(new Blob([new Uint8Array(data)]));
      const paper = new OffscreenCanvas(1, 1).getContext("2d")!;
      paper.drawImage(bitmap, 0, 0);
      const [red = 0, , blue = 0] = paper.getImageData(0, 0, 1, 1).data;
      return red > blue ? "red" : "blue";
    }, png);
  };
  expect(await at(0.2)).toBe("red");
  expect(await at(0.9)).toBe("blue");
  expect(await at(0.02)).toBe("red");
});
