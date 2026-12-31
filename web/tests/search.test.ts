import { readFileSync } from "node:fs";
import { expect, type Page } from "@playwright/test";
import { areRead, checkScreen, choose, line, newPerson, putFiles, test } from "./screens.ts";

/** On the phone a page of its own has the field. */
async function openSearch(page: Page, isMobile: boolean, name = "Search files") {
  if (isMobile) await page.getByRole("link", { name: "Search", exact: false }).click();
  return page.getByRole("searchbox", { name });
}

test("search finds a part of a name everywhere", async ({ browser, isMobile }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Photos/Sea.txt": "blue", "Budget.txt": "twelve" });
  const field = await openSearch(page, isMobile);
  await field.fill("EA.t");
  await expect(line(page, "Sea.txt")).toBeVisible();
  await expect(line(page, "Sea.txt")).toContainText("Photos");
  await checkScreen(page);
  await field.fill("nothing like this");
  await expect(page.getByText("Nothing found for “nothing like this”")).toBeVisible();
  await checkScreen(page);
  await field.fill('"sea blue"');
  await expect(page.getByText("Nothing found for “sea blue”")).toBeVisible();
  await page.getByRole("link", { name: "Search without quotes" }).click();
  await expect(field).toHaveValue("sea blue");
  await expect(page.getByRole("link", { name: "Search without quotes" })).toHaveCount(0);
  await field.fill("ea");
  await expect(page.getByText("No name begins with “ea”")).toBeVisible();
  await field.fill("sea");
  await expect(line(page, "Sea.txt")).toBeVisible();
  await page.reload();
  await expect(field).toHaveValue("sea");
  await expect(line(page, "Sea.txt")).toBeVisible();
});

test("somebody types as fast or as slowly as they like", async ({ browser, isMobile }) => {
  const { page } = await newPerson(browser);
  const field = await openSearch(page, isMobile);
  await field.pressSequentially("floor plan garden", { delay: 170 });
  await expect(page).toHaveURL(/text=floor\+plan\+garden/);
  await expect(field).toHaveValue("floor plan garden");
  await field.press("Space");
  await page.waitForTimeout(400); // longer than the search waits for the next letter
  await field.pressSequentially("shed");
  await expect(page).toHaveURL(/garden\+shed/);
  await expect(field).toHaveValue("floor plan garden shed");
  await page.getByRole("button", { name: "Clear search" }).click();
  await expect(field).toHaveValue("");
  await expect(field).toBeFocused();
  await expect(page).toHaveURL(/\/search$/);
});

test("what does not answer says so, and can be asked again", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "owl.txt": "a bird", "birds.txt": "an owl" });
  await areRead(page);
  const again = page.getByRole("button", { name: "Try again" });
  for (const [broken, way] of [
    [/api\/search\?/, "/search?text=owl"],
    [/search\/filters/, "/search?text=owl&type=text"],
    [/search\/similar/, "/search?like=01890000-0000-7000-8000-000000000000"],
  ] as const) {
    await page.route(broken, (route) => route.fulfill({ status: 500 }));
    await page.goto(way);
    await expect(again).toBeVisible({ timeout: 15_000 });
    await checkScreen(page);
    await page.unroute(broken);
    await again.click();
    await expect(again).toHaveCount(0);
  }
  await expect(page.getByText("This file is not here any more.")).toBeVisible();
});

test("search finds what is written in a file", async ({ browser, isMobile }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    "Harbour.txt": "The boats leave at nine.",
    "Letter.pdf": readFileSync("../server/helper/tests/files/letter.pdf"),
    "Plan.txt": "First the harbour, then the lighthouse. The harbour is small.",
  });
  await page.reload();
  const field = await openSearch(page, isMobile);
  await field.fill("harb");
  const inside = page.getByRole("rowgroup", { name: "Inside files" });
  await expect(inside.getByRole("row"), "each file is there once").toHaveCount(1);
  await expect(inside.locator("mark")).toHaveText(["harbour", "harbour"]);
  await expect(page.getByRole("row")).toHaveCount(2);
  await checkScreen(page);
  await page.getByRole("grid").focus();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(line(page, "Plan.txt"), "from one part into the next").toHaveAttribute(
    "aria-selected",
    "true",
  );
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Plan.txt" })).toBeVisible();
  await page.goBack();

  await field.fill("lighthouse lease");
  await expect(line(page, "Letter.pdf")).toContainText("A lease for the lighthouse");
  await field.fill("no such words");
  await expect(page.getByText("Nothing found for “no such words”")).toBeVisible();
  await field.fill("nothing of this");
  await expect(page.getByText("Nothing found for “nothing of this”")).toBeVisible();
  await field.fill('"no such words"');
  await expect(page.getByText("Nothing found for “no such words”")).toBeVisible();

  // The answer takes a while: nobody says that there is nothing, and what is old looks like it.
  let answer = Promise.withResolvers<void>();
  await page.route(/search\/inside/, async (route) => {
    await answer.promise;
    await route.continue();
  });
  await field.fill("small harbour");
  await expect(page.getByRole("status", { name: "Loading" })).toBeVisible();
  await expect(page.getByText("Inside files")).toBeVisible();
  await expect(page.getByText("Nothing found")).toBeHidden();
  answer.resolve();
  await expect(inside.getByRole("row")).toHaveCount(1);
  await expect(inside).not.toHaveAttribute("aria-busy");
  answer = Promise.withResolvers<void>();
  await field.fill("boats leave");
  await expect(inside).toHaveAttribute("aria-busy", "true");
  await expect(line(page, "Plan.txt")).toBeVisible();
  answer.resolve();
  await expect(line(page, "Harbour.txt")).toBeVisible();
  await expect(inside).not.toHaveAttribute("aria-busy");
  await page.unroute(/search\/inside/);

  // What the search says about itself: it is not done yet, or it does not answer.
  await page.route(/search\/inside/, async (route) =>
    route.fulfill({ json: { files: [], unread: 1234 } }),
  );
  const unread = page.getByText("1,234 new files are not read yet");
  await field.fill('"lighthouse keeper"');
  await expect(unread).toBeVisible();
  // Whoever found something does not need to know.
  await field.fill("plan");
  await expect(line(page, "Plan.txt")).toBeVisible();
  await expect(unread).toHaveCount(0);
  await page.unroute(/search\/inside/);
  await page.route(/search\/(inside|similar)/, async (route) => route.fulfill({ status: 500 }));
  await field.fill("harbours");
  await expect(page.getByRole("alert").getByText("does not answer")).toBeVisible();
  await expect(page.getByText("No name with “harbours”")).toBeVisible();
  await checkScreen(page);
});

test("what the search finds later does not move the rest away", async ({ browser }) => {
  const { page } = await newPerson(browser);
  const files = {
    "1.txt": "a barn owl",
    "2.txt": "an owl",
    "3.txt": "owl, owl, owl",
  };
  await putFiles(page, files);
  await areRead(page);
  const names = page.getByRole("rowgroup", { name: "Inside files" }).getByRole("link");
  await page.goto("/search?text=owl");
  await expect(names).toHaveCount(3);
  const all = await names.allTextContents();
  let times = 0;
  await page.route(/search\/inside/, async (route) => {
    const answer = await route.fetch();
    const { files: found } = await answer.json();
    // The first time, the best one is still being read.
    const json = times++ ? { files: found, unread: 0 } : { files: found.slice(1), unread: 1 };
    await route.fulfill({ json });
  });
  await page.reload();
  await expect(names).toHaveText(all.slice(1));
  await expect(names).toHaveText([...all.slice(1), all[0]!], { timeout: 8000 });
});

test("whichever answer of the search comes first", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "owl.txt": "a bird", "birds.txt": "an owl" });
  await areRead(page);
  for (const late of [/api\/search\?/, /search\/inside/]) {
    const answer = Promise.withResolvers<void>();
    await page.route(late, (route) => answer.promise.then(() => route.continue()));
    const [first] = await Promise.all([
      page.waitForResponse((it) => it.url().includes("/api/search") && !late.test(it.url())),
      page.goto("/search?text=owl"),
    ]);
    await first.finished();
    answer.resolve();
    await expect(line(page, "owl.txt")).toBeVisible();
    await expect(line(page, "birds.txt")).toBeVisible();
    await page.unroute(late);
  }
});

const chip = (page: Page, name: string) =>
  page.getByRole("group", { name: "Filters" }).getByRole("button", { name, exact: true });

/** One of the filters from its menu. */
async function filter(page: Page, name: string, choice: string | RegExp) {
  await chip(page, name).click();
  await page.getByRole("menuitemradio", { name: choice }).click();
  await expect(page.getByRole("menu")).toHaveCount(0);
}

const PDF = readFileSync("../server/helper/tests/files/letter.pdf");

test("the search begins in the open folder, and one press looks everywhere", async ({
  browser,
  isMobile,
}) => {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    "House/Boat plan.txt": "a",
    "Boat list.txt": "b",
    "House/Old/Boats.txt": "c",
  });
  await page.goto("/");
  await line(page, "House").getByRole("link").click();
  await expect(page.getByRole("heading", { name: "House" })).toBeVisible();
  if (isMobile) await page.getByRole("link", { name: "Search in House" }).click();
  const field = page.getByRole("searchbox", {
    name: isMobile ? "Search files" : "Search in House",
  });
  if (isMobile) await expect(field).toBeFocused();
  await field.fill("boat");
  await expect(page.getByRole("row")).toHaveCount(2);
  await expect(chip(page, "House")).toBeVisible();
  await expect(page.locator('#content [aria-busy="true"]')).toHaveCount(0);
  await checkScreen(page);
  await page.getByRole("link", { name: "1 more in all files" }).click();
  await expect(page.getByRole("row")).toHaveCount(3);
  await expect(chip(page, "House")).toHaveCount(0);
  await page.goBack();
  await expect(page.getByRole("row")).toHaveCount(2);
  await page.getByRole("button", { name: "Remove the filter “House”" }).click();
  await expect(page.getByRole("row")).toHaveCount(3);
});

test("filters say how much they find, and there is always a way on", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    "Boat.pdf": PDF,
    "Boat.txt": "a",
    "Boat list.txt": "b",
    "Sea.png": "c",
  });
  await page.goto("/search?text=boat");
  await expect(page.getByText("3 found")).toBeVisible();
  await chip(page, "Type").click();
  const choices = page.getByRole("menuitemradio");
  await expect(choices, "what finds nothing is not there").toHaveText([/PDFs\s*1/, /Texts\s*2/]);
  await checkScreen(page);
  await choices.first().click();
  await expect(page.getByRole("row")).toHaveCount(1);
  await expect(chip(page, "PDFs"), "the keyboard goes on from there").toBeFocused();

  await filter(page, "PDFs", /Texts/);
  await expect(page.getByRole("row")).toHaveCount(2);
  await page.goto("/search?text=sea&type=pdf");
  await expect(page.getByText("Nothing fits all of this")).toBeVisible();
  await checkScreen(page);
  await page.getByRole("link", { name: "Without “PDFs”: 1" }).click();
  await expect(line(page, "Sea.png")).toBeVisible();

  // Only a filter, without words.
  await page.goto("/search");
  await expect(page.getByText(/^Type part of a name/)).toBeVisible();
  await filter(page, "Type", /PDFs/);
  await expect(page.getByRole("row")).toHaveCount(1);
});

test("typed words are offered as filters, and stay words until somebody says so", async ({
  browser,
  isMobile,
}) => {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    "Boat.pdf": PDF,
    "Boat.txt": "a",
    "Boat pdf.txt": "b",
  });
  const field = await openSearch(page, isMobile);
  await field.fill("boat pdf");
  const offer = page.getByRole("group", { name: "Only show" }).getByRole("button");
  await expect(offer).toHaveText(/PDFs\s*1/);
  await expect(line(page, "Boat pdf.txt"), "the words still count").toBeVisible();
  await checkScreen(page);
  if (isMobile) await offer.click();
  else await field.press("Tab");
  await expect(field).toHaveValue("boat");
  await expect(chip(page, "PDFs")).toBeVisible();
  await expect(page.getByRole("row")).toHaveCount(1);
  await expect(line(page, "Boat.pdf")).toBeVisible();
});

test("a file opens where the words are", async ({ browser }) => {
  const { page } = await newPerson(browser);
  const many = Array.from({ length: 400 }, (_, n) => `Line ${n} is about something else.`);
  await putFiles(page, {
    "Long.txt": [...many, "Here the well-known harbour opens at nine.", ...many].join("\n\n"),
    "Letter.pdf": PDF,
  });
  await areRead(page);
  await page.goto("/search?text=harbour nine");
  await line(page, "Long.txt").getByRole("link").click();
  const viewer = page.getByRole("dialog", { name: "Long.txt" });
  await expect(viewer.getByRole("search").getByRole("status")).toHaveText("1 of 2");
  await expect(viewer.getByRole("searchbox"), "no keyboard covers it").not.toBeFocused();
  await expect(viewer.getByText(/Here the well-known harbour opens/)).toBeVisible();
  expect(await viewer.locator("[data-scrolls]").evaluate((box) => box.scrollTop)).toBeGreaterThan(
    5000,
  );
  await viewer.getByRole("searchbox").fill("well-known");
  await expect(viewer.getByRole("search").getByRole("status")).toHaveText("1 of 1");
  await checkScreen(page);
  await page.goto("/search?text=lighthouse lease");
  await line(page, "Letter.pdf").getByRole("link").click();
  const letter = page.getByRole("dialog", { name: "Letter.pdf" });
  await expect(letter.locator(".highlight").first()).toBeVisible();
  await expect(letter.getByRole("search").getByRole("status")).toHaveText(/^1 of/);
});

test("files about the same stand below, also in other words", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, {
    "Park Road.txt":
      "Lease agreement. The landlord lets the flat to the tenant for twelve months. The rent of 950 pounds is due on the first day of each month.",
    "Weber.txt":
      "Mietvertrag. Der Vermieter vermietet der Mieterin die Wohnung im zweiten Stock. Die monatliche Miete beträgt 780 Euro, die Kaution drei Monatsmieten.",
    "Balu.txt": "Pet passport. Balu, Labrador, male. The rabies shot is valid for three years.",
  });
  // Another test may have brought a very long file right before, and that takes its time.
  test.setTimeout(150_000);
  await page.goto("/search?text=apartment+contract");
  const similar = page.getByRole("rowgroup", { name: "Similar" });
  await expect(similar.getByRole("row")).toHaveCount(2, { timeout: 120_000 });
  await expect(page.getByText("Nothing with exactly these words")).toBeVisible();
  await expect(line(page, "Weber.txt")).toContainText("Mietvertrag. Der Vermieter");
  await checkScreen(page);

  await page.goto("/search?text=lease");
  await expect(page.getByRole("rowgroup", { name: "Inside files" }).getByRole("row")).toHaveCount(
    1,
  );
  await expect(similar.getByRole("row"), "each file is there once").toHaveCount(1);

  await choose(page, "Park Road.txt", "Similar files");
  await expect(
    page.getByRole("button", { name: "Similar to Park Road.txt", exact: true }),
  ).toBeVisible();
  await expect(line(page, "Weber.txt")).toBeVisible();
  await expect(page.getByRole("row")).toHaveCount(1);
  await expect(page.getByText("1 found")).toBeVisible();
  await checkScreen(page);
  await choose(page, "Weber.txt", "Similar files");
  await expect(line(page, "Park Road.txt")).toBeVisible();

  await page.goto('/search?text="apartment contract"');
  await expect(page.getByText(/Nothing found/)).toBeVisible();
  await expect(similar).toBeHidden();
});

test("a saved search keeps itself up to date", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Boat.pdf": PDF, "Boat.txt": "a" });
  await page.goto("/search?text=boat&type=pdf");
  await page.getByRole("button", { name: "Save search" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByLabel("Name")).toHaveValue("boat, PDFs");
  await checkScreen(page);
  await dialog.getByLabel("Name").fill("Boats");
  await dialog.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Boats" })).toBeVisible();

  await page.goto("/");
  const saved = page.getByRole("list", { name: "Saved searches" }).getByRole("link");
  await expect(saved).toHaveText(["Boats"]);
  await checkScreen(page);
  await saved.click();
  await expect(page.getByRole("row")).toHaveCount(1);
  await putFiles(page, { "Boat 2.pdf": PDF });
  await expect(page.getByRole("row"), "without asking again").toHaveCount(2);

  // Another filter in it, and then it is kept with that one.
  await page.getByRole("button", { name: "Remove the filter “PDFs”" }).click();
  await expect(chip(page, "Type")).toBeVisible();
  await page.getByRole("button", { name: "Save search" }).click();
  await checkScreen(page);
  await page.getByRole("menuitem", { name: "Save changes to “Boats”" }).click();
  await expect(page.getByRole("heading", { name: "Boats" })).toBeVisible();
  await page.goto("/search");
  await saved.click();
  await expect(chip(page, "Type")).toBeVisible();

  const more = page.getByRole("button", { name: "More options for Boats" });
  await more.click();
  await page.getByRole("menuitem", { name: "Rename" }).click();
  await dialog.getByLabel("Name").fill("All boats");
  await dialog.getByRole("button", { name: "Rename" }).click();
  await expect(page.getByRole("heading", { name: "All boats" })).toBeVisible();
  await page.getByRole("button", { name: "More options for All boats" }).click();
  await page.getByRole("menuitem", { name: "Remove" }).click();
  await expect(page).toHaveURL(/\/search$/);
  await expect(saved).toHaveCount(0);
  await expect(page.getByText("Saved search “All boats” removed")).toBeVisible();
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(saved, "as it was").toHaveText(["All boats"]);
  await expect(page.getByRole("row"), "nothing is asked any more").toHaveCount(0);
  await checkScreen(page);
});

test("days of my own", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Boat.pdf": PDF, "Sea.txt": "a" });
  await page.goto("/search?text=sea&date=last-year");
  await expect(page.getByText("Nothing fits all of this")).toBeVisible();
  await chip(page, "Last year").click();
  await page.getByRole("menuitem", { name: "Choose days…" }).click();
  const dialog = page.getByRole("dialog", { name: "Choose days" });
  await checkScreen(page);
  await dialog.locator("[data-today]").first().click();
  await dialog.getByRole("button", { name: "Show" }).click();
  await expect(line(page, "Sea.txt")).toBeVisible();
});

test("many files come while somebody scrolls", async ({ browser }) => {
  const { page } = await newPerson(browser);
  const files = Array.from({ length: 230 }, (_, n) => [`boats/Boat ${n}.txt`, `${n}`]);
  await putFiles(page, Object.fromEntries(files));
  await page.goto("/search?text=boat");
  await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "100");
  await page.getByRole("grid").focus();
  await page.keyboard.press("End");
  await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "200");
  await page.keyboard.press("End");
  await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "231");
});
