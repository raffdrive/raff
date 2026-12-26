import { deflateSync } from "node:zlib";
import { expect, type Page, test } from "@playwright/test";
import { checkScreen, goTo, line, newPerson, putFiles } from "./screens.ts";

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

test("one file after the other", async ({ browser }) => {
  const { page } = await newPerson(browser);
  const errors: string[] = [];
  page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
  page.on("pageerror", ({ message }) => errors.push(message));
  await putFiles(page, {
    "1.png": picture,
    "2.txt": "<b>only words</b>",
    "3.pdf": pdf(["First page", "Second page"]),
    "4.docx": "nothing to see",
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
  await next(page, "4.docx");
  await expect(dialog.getByText("There is no preview")).toBeVisible();
  await checkScreen(page);
  const download = page.waitForEvent("download");
  await dialog.getByRole("button", { name: "Download" }).last().click();
  expect((await download).suggestedFilename()).toBe("4.docx");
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
  await putFiles(page, { "bad.txt": "a", "locked.zip": "b", "odd.txt": "c" });
  const says = { "bad.txt": "infected", "locked.zip": "not_scannable", "odd.txt": "not_scannable" };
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
  await next(page, "locked.zip");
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
