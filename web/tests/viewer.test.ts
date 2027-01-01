import { readFileSync } from "node:fs";
import { deflateSync } from "node:zlib";
import { expect, type Page } from "@playwright/test";
import { areRead, checkScreen, goTo, line, newPerson, putFiles, test } from "./screens.ts";

/** A blue picture, a few pixels wide. */
const picture = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
  "base64",
);

/** A PDF with these words, one page for each. */
function pdf(words: string[]) {
  const kids = words.map((_, n) => `${4 + n * 2} 0 R`).join(" ");
  const parts = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    `<< /Type /Pages /Kids [${kids}] /Count ${words.length} >>`,
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
  ];
  for (const [n, word] of words.entries()) {
    const text = deflateSync(`BT /F1 40 Tf 80 600 Td (${word}) Tj ET`).toString("hex");
    const font = "/Resources << /Font << /F1 3 0 R >> >>";
    parts.push(
      `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents ${5 + n * 2} 0 R ${font} >>`,
      `<< /Length ${text.length + 1} /Filter [/ASCIIHexDecode /FlateDecode] >>\nstream\n${text}>\nendstream`,
    );
  }
  const body = parts.map((part, n) => `${n + 1} 0 obj\n${part}\nendobj\n`).join("");
  return `%PDF-1.7\n${body}trailer << /Root 1 0 R /Size ${parts.length + 1} >>\n%%EOF`;
}

const next = async (page: Page, name: string) => {
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("dialog", { name, exact: true })).toBeVisible();
};

test("the server hears once that a file is open", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "1.txt": "one", "2.txt": "two" });
  let times = 0;
  page.on("request", (request) => {
    if (/\/items\/[^/]+\/opened$/.test(request.url())) times += 1;
  });
  for (const [list, all] of [
    ["/", 1],
    ["/recent", 2],
  ] as const) {
    await page.goto(list);
    await line(page, "1.txt").getByRole("link").click();
    await expect(page.getByRole("dialog", { name: "1.txt", exact: true })).toBeVisible();
    await page.waitForTimeout(1000);
    expect(times, list).toBe(all);
  }
});

test("one file after the other", async ({ browser }) => {
  const { page } = await newPerson(browser);
  const errors: string[] = [];
  page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
  page.on("pageerror", ({ message }) => errors.push(message));
  await putFiles(page, {
    "1.png": picture,
    "2.txt": "<b>only words</b>",
    "3.pdf": pdf(["First page", "Second page"]),
    "4.epub": Buffer.from("PK\x03\x04 and more"),
    "5.html": "<script>document.title = 'mine'</script>",
  });
  await page.reload();
  await line(page, "1.png").getByRole("link").click();
  const dialog = page.getByRole("dialog");
  const image = dialog.getByRole("img", { name: "1.png" });
  await expect(image).toHaveJSProperty("naturalWidth", 1);
  await expect(page).toHaveURL(/open=/);
  await checkScreen(page);

  await next(page, "2.txt");
  await expect(dialog.getByText("<b>only words</b>")).toBeVisible();
  await checkScreen(page);
  await next(page, "3.pdf");
  await expect(dialog.getByText("Second page")).toBeVisible();
  await checkScreen(page);
  await next(page, "4.epub");
  await expect(dialog.getByText("There is no preview")).toBeVisible();
  await checkScreen(page);
  const download = page.waitForEvent("download");
  await dialog.getByRole("button", { name: "Download" }).last().click();
  expect((await download).suggestedFilename()).toBe("4.epub");
  await next(page, "5.html");
  await expect(dialog.getByText("document.title = 'mine'"), "never run").toBeVisible();
  await page.keyboard.press("ArrowRight");
  await expect(dialog, "nothing after the last one").toHaveAccessibleName("5.html");

  await page.reload();
  await expect(dialog, "the address leads to it").toHaveAccessibleName("5.html");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(page).toHaveURL("/");
  expect(errors).toEqual([]);
});

test("a file opens as what it is, whatever its name says", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    Contract: pdf(["Signed by both"]),
    Makefile: "all: build",
    Scan: picture,
    "Wrong.docx": pdf(["No letter at all"]),
  });
  await areRead(page);
  await page.reload();
  const dialog = page.getByRole("dialog");
  await line(page, "Contract").getByRole("link").click();
  await expect(dialog.getByText("Signed by both")).toBeVisible();
  await next(page, "Makefile");
  await expect(dialog.getByText("all: build")).toBeVisible();
  await next(page, "Scan");
  const image = dialog.getByRole("img", { name: "Scan" });
  await expect(image).toHaveJSProperty("naturalWidth", 1);
  await next(page, "Wrong.docx");
  await expect(dialog.getByText("No letter at all")).toBeVisible();
});

/** How big a picture or a page is on the screen, and where one place of it is. */
const boxOf = async (page: Page, what: string) =>
  (await page.getByRole("dialog").locator(what).first().boundingBox())!;

test("a picture gets bigger and smaller", async ({ browser, isMobile }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "1.png": picture, "2.png": picture });
  await page.reload();
  await line(page, "1.png").getByRole("link").click();
  const dialog = page.getByRole("dialog");
  const image = 'img[alt="1.png"]';
  await expect(dialog.locator(image)).toHaveJSProperty("complete", true);
  const width = async () => (await boxOf(page, image)).width;
  const small = await width();
  const times = (zoom: number) =>
    expect.poll(async () => (await width()) / small).toBeCloseTo(zoom, 3);

  await page.keyboard.press("+");
  await times(1.25);
  await page.keyboard.press("0");
  await times(1);
  for (let press = 0; press < 4; press++) await page.keyboard.press("+");
  await times(1.25 ** 4); // each of them counts, although it moves slowly
  await page.keyboard.press("0");
  await times(1);

  // The wheel makes bigger what is under the mouse, and that stays where it is.
  const { x, y, height } = await boxOf(page, image);
  const part = isMobile ? { x: 0.25, y: 0.5 } : { x: 0.5, y: 0.25 };
  const at = { x: x + small * part.x, y: y + height * part.y };
  if (!isMobile) {
    await page.mouse.move(at.x, at.y);
    await page.mouse.wheel(0, -120);
    await page.mouse.wheel(0, -120);
    await times(1.5625);
    await page.keyboard.press("0");
    await times(1);
  }
  const press = () =>
    isMobile ? page.touchscreen.tap(at.x, at.y) : page.mouse.click(at.x, at.y, { delay: 5 });
  await press();
  await press();
  await times(2.5);
  const now = await boxOf(page, image);
  expect((at.x - now.x) / now.width, "what was pressed is still there").toBeCloseTo(part.x, 1);
  expect((at.y - now.y) / now.height).toBeCloseTo(part.y, 1);

  if (!isMobile) {
    await page.mouse.down();
    await page.mouse.move(at.x - 50, at.y - 30, { steps: 3 });
    await page.mouse.up();
    const pulled = await boxOf(page, image);
    const moved = Math.hypot(pulled.x - now.x + 50, pulled.y - now.y + 30);
    expect(moved, "it goes with the mouse").toBeLessThan(2);
    await page.keyboard.press("ArrowRight");
    await expect.poll(async () => (await boxOf(page, image)).x).toBeLessThan(pulled.x);
    await checkScreen(page);
    await dialog.getByRole("button", { name: "Zoom out" }).click();
    await times(2);
    await dialog.getByRole("button", { name: "Zoom in" }).click();
    await times(2.5);
    // The keyboard is on that button now, and it still does not leave the picture.
    const { x: before } = await boxOf(page, image);
    await page.keyboard.press("ArrowRight");
    await expect.poll(async () => (await boxOf(page, image)).x).toBeLessThan(before);
    await expect(dialog).toHaveAccessibleName("1.png");
    await dialog.getByTitle("Fit to screen").click();
    await times(1);
  }
  await page.keyboard.press("0");
  await times(1);
  await next(page, "2.png");
  await expect(dialog.getByText("100 %")).toBeAttached();
});

test("tiles say how much of a file is here", async ({ browser }) => {
  const { page } = await newPerson(browser);
  const rest = Buffer.alloc(3_000_000, "%");
  await putFiles(page, { "large.pdf": Buffer.concat([Buffer.from(pdf(["At last"])), rest]) });
  await page.goto("/");
  const chrome = await page.context().newCDPSession(page);
  const slow = { offline: false, latency: 20, uploadThroughput: -1 };
  await chrome.send("Network.emulateNetworkConditions", { ...slow, downloadThroughput: 600_000 });
  await line(page, "large.pdf").getByRole("link").click();
  const dialog = page.getByRole("dialog");
  const tiles = dialog.getByRole("progressbar", { name: "Loading" });
  await expect(tiles).toHaveAttribute("aria-valuetext", /^[\d.]+ .?B of 3 MB$/);
  const now = async () => Number(await tiles.getAttribute("aria-valuenow"));
  const first = await now();
  await expect.poll(now, "it goes on").toBeGreaterThan(first);
  await checkScreen(page);
  await chrome.send("Network.emulateNetworkConditions", { ...slow, downloadThroughput: -1 });
  await expect(dialog.getByText("At last")).toBeVisible();
  await expect(tiles).toHaveCount(0);
});

test("a long PDF: pages, zoom and search", async ({ browser, isMobile }) => {
  const { page } = await newPerson(browser);
  const words = Array.from({ length: 40 }, (_, n) =>
    n % 13 === 5 ? "a whale" : `number ${n + 1}`,
  );
  await putFiles(page, { "book.pdf": pdf(words), "next.pdf": pdf(["Another"]) });
  await page.reload();
  const answer = Promise.withResolvers<void>();
  await page.route(/content/, (route) => answer.promise.then(() => route.continue()));
  await line(page, "book.pdf").getByRole("link").click();
  const dialog = page.getByRole("dialog");
  await expect(
    dialog.getByRole("status", { name: "Loading" }).or(dialog.locator("img")),
  ).toBeAttached();
  answer.resolve();
  await expect(dialog.getByText("Page 1 of 40")).toBeVisible();
  await expect(dialog.getByText("number 1", { exact: true })).toBeVisible();
  const top = async () => (await boxOf(page, ".page")).y;
  const start = await top();
  await page.keyboard.press("PageDown");
  await expect.poll(top, "it can be read at once").toBeLessThan(start - 100);
  await page.keyboard.press("Home");
  await expect.poll(top).toBe(start);
  const { width } = await boxOf(page, ".page");
  const times = (zoom: number) =>
    expect.poll(async () => (await boxOf(page, ".page")).width / width).toBeCloseTo(zoom, 1);

  // Selecting words first, because a page that is drawn again loses the keyboard.
  await dialog.getByText("number 1", { exact: true }).dblclick();
  await page.keyboard.press("+");
  await page.keyboard.press("+");
  await times(1.5625);
  await page.keyboard.press("0");
  await times(1);
  if (!isMobile) {
    await page.mouse.move(400, 400);
    await page.keyboard.down("Control");
    await page.mouse.wheel(0, -120);
    await page.keyboard.up("Control");
    await times(1.25);
    await page.mouse.wheel(0, 3000);
    await expect(dialog.getByText("Page 1 of 40"), "alone it scrolls").toHaveCount(0);
    await times(1.25);
  }

  await dialog.getByRole("button", { name: "Search in this file" }).click();
  const field = dialog.getByRole("searchbox");
  const says = dialog.getByRole("search").getByRole("status");
  await expect(field).toBeFocused();
  await page.keyboard.type("whale");
  await expect(says).toHaveText("1 of 3");
  await expect(dialog.getByText("Page 6 of 40")).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(says).toHaveText("2 of 3");
  await expect(dialog.getByText("Page 19 of 40")).toBeVisible();
  await page.keyboard.press("Shift+Enter");
  await expect(says).toHaveText("1 of 3");
  await checkScreen(page);
  await field.fill("shark");
  await expect(says).toHaveText("No matches");
  // With letters twice as big there is still a name, and room to type.
  const letters = (size: string) =>
    page.evaluate((now) => void (document.documentElement.style.fontSize = now), size);
  await letters("200%");
  expect((await dialog.getByRole("heading").boundingBox())!.width).toBeGreaterThan(100);
  expect((await field.boundingBox())!.width).toBeGreaterThan(100);
  await letters("");
  await page.keyboard.press("Escape");
  await expect(field).toHaveCount(0);
  await expect(dialog, "only the search is closed").toBeVisible();
  const before = await top();
  await page.keyboard.press("PageDown");
  await expect.poll(top, "the pages have the keyboard again").toBeLessThan(before);

  await dialog.getByRole("button", { name: "Search in this file" }).click();
  await expect(field).toBeFocused();
  await dialog.getByRole("heading").click();
  await next(page, "next.pdf");
  await expect(dialog.getByText("Page 1 of 1")).toBeVisible();
  await expect(field, "only the last one was searched").toHaveCount(0);
});

test("a PDF with a password", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "locked.pdf": readFileSync("tests/files/locked.pdf") });
  await page.reload();
  await line(page, "locked.pdf").getByRole("link").click();
  const dialog = page.getByRole("dialog");
  const field = dialog.getByLabel("Password", { exact: true });
  await expect(field).toBeFocused();
  await checkScreen(page);
  const search = dialog.getByRole("button", { name: "Search in this file" });
  await expect(search, "nothing to search yet").toHaveCount(0);
  await field.fill("wrong");
  await page.keyboard.press("Enter");
  await expect(dialog.getByRole("alert")).toHaveText("This password is wrong.");
  await field.fill("open sesame");
  await page.keyboard.press("Enter");
  await expect(dialog.getByText("Behind the lock")).toBeVisible();
  await expect(search).toBeVisible();
});

test("back closes it, and the list stands where it was", async ({ browser }) => {
  const { page } = await newPerson(browser);
  const many = Array.from({ length: 150 }, (_, n) => [`${1000 + n}.txt`, `${n}`]);
  await putFiles(page, Object.fromEntries(many));
  await page.reload();
  await line(page, "1000.txt").waitFor();
  await page.mouse.wheel(0, 4000);
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(3500);
  const name = await page.getByRole("row").nth(12).getByRole("link").getAttribute("aria-label");
  const row = line(page, name!);
  await row.evaluate((it) => it.scrollIntoView({ block: "center" }));
  const place = () => row.evaluate((it) => Math.round(it.getBoundingClientRect().top));
  const before = await place();
  await row.getByRole("link").click();
  await expect(page.getByRole("dialog", { name: name! })).toBeVisible();
  await page.goBack();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  // The first file they ever open brings this above the list, which must not move for it.
  await expect(page.getByRole("region", { name: "Quick access" })).toBeAttached();
  expect(await place()).toBe(before);
});

test("what the virus scanner says", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "bad.txt": "a", "locked.pdf": "b", "odd.txt": "c" });
  const says = { "bad.txt": "infected", "locked.pdf": "not_scannable", "odd.txt": "not_scannable" };
  await page.route(/\/api\/folders\//, async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    for (const item of json.items) item.scan = says[item.name as keyof typeof says];
    await route.fulfill({ json });
  });
  await page.reload();
  await expect(line(page, "bad.txt")).toContainText("Virus found");
  await checkScreen(page);
  await line(page, "bad.txt").getByRole("link").click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByRole("alert")).toContainText("it stays closed");
  await expect(dialog.getByText("could not be checked")).toHaveCount(0);
  await checkScreen(page);
  await next(page, "locked.pdf");
  await expect(dialog.getByText("could not be checked for viruses")).toBeVisible();
  await next(page, "odd.txt");
  await expect(dialog.getByText("c", { exact: true })).toBeVisible();
  await expect(dialog.getByText("could not be checked for viruses")).toBeVisible();
  await checkScreen(page);
});

test("through what was opened last, and a picture that is broken", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "a.txt": "a", "b.txt": "b", "c.txt": "c", "d.png": "no picture" });
  await page.reload();
  const dialog = page.getByRole("dialog");
  for (const name of ["a.txt", "b.txt", "c.txt"]) {
    await line(page, name).getByRole("link").click();
    await expect(dialog.getByText(name[0]!, { exact: true })).toBeVisible();
    await page.keyboard.press("Escape");
  }
  await goTo(page, "Recent");
  await line(page, "c.txt").getByRole("link").click();
  await next(page, "b.txt");
  await next(page, "a.txt");
  await page.keyboard.press("Escape");

  await goTo(page, "Files");
  await line(page, "d.png").getByRole("link").click();
  await expect(dialog.getByRole("alert")).toContainText("It may be damaged");
  await expect(dialog.getByRole("button", { name: "Download" })).toHaveCount(2);
  await checkScreen(page);
});

test("a photo shows itself, also one that no browser can open", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    "phone.heic": readFileSync("../server/helper/tests/files/phone.heic"),
    "letter.pdf": readFileSync("../server/helper/tests/files/letter.pdf"),
  });
  await page.reload();
  // It comes by itself, a moment after the file.
  const small = line(page, "phone.heic").locator("img");
  await expect(small).toHaveJSProperty("complete", true);
  await expect(line(page, "letter.pdf").locator("img"), "a page is too small here").toHaveCount(0);

  await line(page, "phone.heic").getByRole("link").click();
  const large = page.getByRole("dialog").getByRole("img", { name: "phone.heic" });
  await expect(large).toHaveAttribute("src", /large=true/);
  await expect(large).toHaveJSProperty("complete", true);
  expect(await large.evaluate((it: HTMLImageElement) => it.naturalWidth)).toBe(64);
  await expect(page.getByRole("dialog").getByRole("img"), "only one is left").toHaveCount(1);
  await checkScreen(page);
  await page.keyboard.press("Escape");

  await page.getByRole("button", { name: "Show as tiles" }).click();
  const page1 = line(page, "letter.pdf").locator("img");
  await expect(page1).toHaveJSProperty("complete", true);
  expect((await page1.boundingBox())!.height, "all of it is in its tile").toBeLessThan(130);
  await checkScreen(page);
});

test("a black drawing can be seen in the dark", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await page.emulateMedia({ colorScheme: "dark" });
  const drawing = '<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><path d="M0 0h9"/>';
  await putFiles(page, { "plan.svg": `${drawing}</svg>` });
  await page.reload();
  await expect(line(page, "plan.svg").locator("img")).toHaveCSS(
    "background-color",
    "rgb(255, 255, 255)",
  );
  await line(page, "plan.svg").getByRole("link").click();
  const paper = page.getByRole("dialog").getByRole("img", { name: "plan.svg" }).locator("..");
  await expect(paper).toHaveCSS("background-color", "rgb(255, 255, 255)");
});

test("nothing turns while a film or a picture is on its way", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "1.png": picture, "2.mp4": "on its way" });
  await page.reload();
  const answer = Promise.withResolvers<void>();
  await page.route(/\/files\//, async (route) => {
    await answer.promise;
    await route.continue();
  });
  await line(page, "1.png").getByRole("link").click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.locator(".bone")).toBeVisible();
  await next(page, "2.mp4");
  // The buttons of the browser bring its turning circle with them.
  await expect(dialog.locator("video")).toHaveJSProperty("controls", false);
  answer.resolve();
  await expect(dialog.getByText("This file is damaged")).toBeVisible();
});

test("the part that shows a PDF gets lost, or is gone after an update", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "plan.pdf": pdf(["Garden"]) });
  let isLost = true;
  let asked = 0;
  await page.route("**/_app/immutable/chunks/*.js", async (route) => {
    const answer = await route.fetch();
    if (!(await answer.text()).includes("getPdfFilename"))
      return route.fulfill({ response: answer });
    asked++;
    return isLost ? route.abort() : route.fulfill({ response: answer });
  });
  await page.reload();
  await line(page, "plan.pdf").getByRole("link").first().click();
  const dialog = page.getByRole("dialog", { name: "plan.pdf" });
  await expect(dialog.getByText("Can't reach Raff")).toBeVisible();
  expect(asked, "it does not give up at once").toBeGreaterThan(2);

  // Raff was updated. Then only the new page knows the new parts.
  await page.route("**/_app/version.json", (route) => {
    isLost = false;
    return route.fulfill({ json: { version: "new" } });
  });
  const fresh = page.waitForEvent("load");
  await dialog.getByRole("button", { name: "Try again" }).click();
  await fresh;
  await expect(dialog.getByText("Garden")).toBeVisible();
});

test("the next person in this browser does not find the pictures", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "sea.png": picture });
  await areRead(page);
  await page.goto("/");
  const image = line(page, "sea.png").locator("img");
  await expect(image).toBeVisible();
  const address = (await image.getAttribute("src"))!;
  const ask = () => page.evaluate(async (to) => (await fetch(to)).status, address);
  expect(await ask()).toBe(200);
  await page.context().clearCookies();
  expect(await ask()).toBe(401);
});
