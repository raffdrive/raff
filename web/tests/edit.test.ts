import { readFileSync } from "node:fs";
import { crc32, deflateSync } from "node:zlib";
import { expect, type Page } from "@playwright/test";
import { ALL, mirrored, pull, turned } from "../src/lib/files/crop.ts";
import { checkScreen, line, newPerson, putFiles, test } from "./screens.ts";

/** A PNG consists of these. */
function part(kind: string, bytes: Buffer) {
  const body = Buffer.concat([Buffer.from(kind), bytes]);
  const [length, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
  length.writeUInt32BE(bytes.length);
  sum.writeUInt32BE(crc32(body));
  return Buffer.concat([length, body, sum]);
}

/** Red on the left and blue on the right, 400 wide and 200 high. */
function picture() {
  const about = Buffer.from([0, 0, 1, 144, 0, 0, 0, 200, 8, 2, 0, 0, 0]);
  const row = [0, ...Array.from({ length: 400 }, (_, x) => (x < 200 ? [200, 0, 0] : [0, 0, 200]))];
  const pixels = Buffer.from(Array.from({ length: 200 }, () => row.flat()).flat());
  const parts = [part("IHDR", about), part("IDAT", deflateSync(pixels)), part("IEND", Buffer.of())];
  return Buffer.concat([Buffer.from("89504e470d0a1a0a", "hex"), ...parts]);
}

/**
 * The size of the open picture, and the colours in the middle of its top and its bottom. Nothing while
 * a new one is on its way.
 */
const look = (page: Page, name: string) =>
  page
    .getByRole("dialog")
    .getByRole("img", { name, exact: true })
    .first()
    .evaluate(async (image: HTMLImageElement) => {
      if (await image.decode().catch(() => true)) return [];
      const { naturalWidth: width, naturalHeight: height } = image;
      const canvas = Object.assign(document.createElement("canvas"), { width, height });
      const paper = canvas.getContext("2d")!;
      paper.drawImage(image, 0, 0);
      const at = (y: number) => {
        const [red, , blue] = paper.getImageData(width / 2, y, 1, 1).data;
        return red! > blue! ? "red" : "blue";
      };
      return [width, height, at(5), at(height - 5)];
    });

/** How wide it is on the screen, if its height is 10. */
const shape = (page: Page, name: string) =>
  page
    .getByRole("dialog")
    .getByRole("img", { name, exact: true })
    .first()
    .evaluate((image) => Math.round((image.clientWidth / image.clientHeight) * 10));

test("the part that stays goes with the picture", () => {
  const crop = { left: 0.1, top: 0.2, right: 0.5, bottom: 0.9 };
  const round = (one: typeof crop) =>
    Object.fromEntries(Object.entries(one).map(([edge, at]) => [edge, Number(at.toFixed(6))]));
  expect(round(turned(crop))).toEqual({ left: 0.1, top: 0.1, right: 0.8, bottom: 0.5 });
  expect(round(turned(turned(turned(turned(crop)))))).toEqual(crop);
  expect(round(mirrored(crop))).toEqual({ left: 0.5, top: 0.2, right: 0.9, bottom: 0.9 });
  expect(round(mirrored(mirrored(crop)))).toEqual(crop);

  expect(round(pull(crop, "", 7, -7)), "never out of the picture").toEqual({
    left: 0.6,
    top: 0,
    right: 1,
    bottom: 0.7,
  });
  expect(round(pull(crop, "nw", 7, 7)), "the edges never pass each other").toEqual({
    left: 0.46,
    top: 0.86,
    right: 0.5,
    bottom: 0.9,
  });
  expect(pull(crop, "se", 7, 7)).toEqual({ ...crop, right: 1, bottom: 1 });
  expect(pull(ALL, "e", -0.5, 3)).toEqual({ ...ALL, right: 0.5 });
});

test("a picture is turned, cut and made smaller, and comes back", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "flag.png": picture() });
  await page.reload();
  await line(page, "flag.png").getByRole("link").click();
  const dialog = page.getByRole("dialog");
  expect((await look(page, "flag.png")).slice(0, 2)).toEqual([400, 200]);
  expect(await shape(page, "flag.png")).toBe(20);

  const edit = dialog.getByRole("button", { name: "Edit picture" });
  await edit.click();
  const save = dialog.getByRole("button", { name: "Save" });
  const [width, height] = [dialog.getByLabel("Width"), dialog.getByLabel("Height")];
  await expect(save, "nothing changed yet").toBeDisabled();
  await expect(width).toHaveValue("400");
  await dialog.getByRole("button", { name: "Rotate right" }).click();
  await expect(width).toHaveValue("200");
  await expect(height).toHaveValue("400");
  await checkScreen(page);

  // Its upper half goes away, with the mouse or a finger. What is left is only blue.
  const corner = (await dialog.getByRole("button", { name: "Top left corner" }).boundingBox())!;
  const other = (await dialog.getByRole("button", { name: "Bottom left corner" }).boundingBox())!;
  const at = [corner.x + 22, corner.y + 22] as const;
  await page.mouse.move(...at);
  await page.mouse.down();
  await page.mouse.move(at[0], at[1] + (other.y - corner.y) * 0.6, { steps: 4 });
  await page.mouse.up();
  await expect(height).toHaveValue("160");
  await dialog.getByRole("button", { name: "Bottom right corner" }).press("Shift+ArrowUp");
  await expect(height).toHaveValue("120");
  await expect(width).toHaveValue("200");
  await width.fill("100");
  await width.press("Tab");
  await expect(height).toHaveValue("60");
  await checkScreen(page);

  await save.click();
  await expect(edit).toBeVisible();
  await expect(save).toHaveCount(0);
  await expect.poll(() => look(page, "flag.png")).toEqual([100, 60, "blue", "blue"]);
  expect(await shape(page, "flag.png"), "shown in its new shape").toBe(17);

  await dialog.getByRole("button", { name: "Undo" }).click();
  await expect.poll(async () => (await look(page, "flag.png"))[0]).toBe(400);
  expect(await shape(page, "flag.png")).toBe(20);
});

test("whoever leaves while it is saved goes on with something else", async ({ browser }) => {
  const { page } = await newPerson(browser);
  // Everything that gives up after a while does so a hundred times earlier.
  await page.addInitScript(() => {
    const after = AbortSignal.timeout.bind(AbortSignal);
    AbortSignal.timeout = (milliseconds) => after(milliseconds / 100);
  });
  await putFiles(page, { "a.png": picture(), "b.png": picture() });
  await page.reload();
  const dialog = page.getByRole("dialog");
  const editor = dialog.getByRole("group", { name: "Edit picture" });
  const press = (name: string) => dialog.getByRole("button", { name, exact: true }).click();
  const { promise, resolve: goOn } = Promise.withResolvers<void>();
  await page.route(/\/edit$/, (route) => promise.then(() => route.continue()));
  await line(page, "a.png").getByRole("link").click();
  await press("Edit picture");
  await expect(editor, "the keyboard is in it").toBeFocused();
  await press("Rotate right");
  await press("Save");
  const off = dialog.locator("[inert]").getByRole("button", { name: "Rotate right" });
  await expect(off, "nothing can change any more").toBeVisible();
  await page.waitForTimeout(500); // a hundred times as long, and it would be over
  await expect(editor).toBeVisible();
  await editor.getByRole("button", { name: "Close" }).click();
  await expect(dialog.getByText("still being saved")).toBeVisible();
  await page.keyboard.press("ArrowRight");
  await press("Edit picture");
  goOn();
  await expect(dialog.getByRole("button", { name: "Undo" })).toBeVisible();
  await expect(dialog).toHaveAccessibleName("b.png");
  await expect(editor, "nobody is called back").toBeVisible();

  // Somebody else deletes it. Then nobody changes the next one by mistake.
  const open = new URL(page.url()).searchParams.get("open");
  await page.request.delete(`/api/items/${open}`);
  await expect(dialog).toHaveAccessibleName("a.png");
  await expect(editor).toHaveCount(0);
  await expect(dialog.getByText("not here any more")).toBeVisible();
});

test("a picture that does not arrive can be asked for again", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "flag.png": picture() });
  await page.reload();
  const { promise, resolve: fail } = Promise.withResolvers<void>();
  await page.route(/\/content/, (route) => promise.then(() => route.abort()));
  await line(page, "flag.png").getByRole("link").click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "Edit picture" }).click();
  const editor = dialog.getByRole("group", { name: "Edit picture" });
  await expect(editor.getByRole("status", { name: "Loading" })).toBeAttached();
  const { y } = (await editor.getByLabel("Width").boundingBox())!;
  fail();
  await expect(editor.getByRole("alert")).toHaveText(/did not arrive/);
  await page.unroute(/\/content/);
  await editor.getByRole("button", { name: "Try again" }).click();
  await expect(editor.getByLabel("Width")).toHaveValue("400");
  expect((await editor.getByLabel("Width").boundingBox())!.y, "nothing moved").toBe(y);
  await editor.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog.getByText("Can't reach Raff")).toHaveCount(0);
  await expect.poll(() => shape(page, "flag.png")).toBe(20);
});

test("flipped and turned as it was shown, and Escape changes nothing", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "flag.png": picture(), "next.png": picture() });
  await page.reload();
  await line(page, "flag.png").getByRole("link").click();
  const dialog = page.getByRole("dialog");
  const press = (name: string) => dialog.getByRole("button", { name, exact: true }).click();
  await press("Edit picture");
  await press("Rotate right");
  await page.keyboard.press("Escape");
  await expect(dialog.getByRole("button", { name: "Save" })).toHaveCount(0);
  await expect(dialog, "only the changes are gone").toBeVisible();
  expect((await look(page, "flag.png")).slice(0, 2)).toEqual([400, 200]);

  // Red comes to the top when it is turned to the right, and to the bottom if it was flipped first.
  await press("Edit picture");
  await press("Flip");
  await press("Rotate right");
  await page.keyboard.press("ArrowRight");
  await expect(dialog, "the arrows do not leave").toHaveAccessibleName("flag.png");
  const message = "Many pictures are changed right now.";
  const once = { times: 1 };
  await page.route(/\/edit$/, (it) => it.fulfill({ status: 503, json: { message } }), once);
  await press("Save");
  await expect(dialog.getByRole("alert")).toHaveText(message);
  await press("Save");
  await expect.poll(() => look(page, "flag.png")).toEqual([200, 400, "blue", "red"]);
});

test("what no browser can show gets a new picture beside it", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    "phone.heic": readFileSync("../server/helper/tests/files/phone.heic"),
    "words.txt": "words",
    "moves.gif": "GIF89a",
  });
  await page.reload();
  await expect(line(page, "phone.heic").locator("img")).toHaveJSProperty("complete", true);
  const dialog = page.getByRole("dialog");
  const edit = dialog.getByRole("button", { name: "Edit picture" });
  for (const name of ["words.txt", "moves.gif"]) {
    await line(page, name).getByRole("link").click();
    await expect(dialog).toHaveAccessibleName(name);
    await expect(edit).toHaveCount(0);
    await page.keyboard.press("Escape");
  }
  const itself = `${await line(page, "phone.heic").getAttribute("data-id")}/content`;
  const asked: string[] = [];
  page.on("request", (it) => it.url().includes(itself) && asked.push(it.url()));
  await line(page, "phone.heic").getByRole("link").click();
  await edit.click();
  await expect(dialog.getByRole("button", { name: "Top left corner" })).toBeVisible();
  expect(asked, "no browser can do anything with the file itself").toEqual([]);
  await dialog.getByRole("button", { name: "Rotate left" }).click();
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog).toHaveAccessibleName("phone.jpg");
  await page.keyboard.press("Escape");
  await expect(line(page, "phone.heic")).toBeVisible();
});
