import { expect, type Page } from "@playwright/test";
import { checkScreen, choose, line, newPerson, putFiles, test } from "./screens.ts";

const list = `# Trip

Bring **bread** and [a map](https://example.com/map), not [this](javascript:alert(1)).

- [x] Book the boat
- [ ] Pack

| Day | Place |
| --- | --- |
| 1 | The sea |

<img src=x onerror=alert(1)> ![Boat](https://example.com/boat.png)

مرحبا بالعالم
`;
const code = `// says hello
export function hello(name: string) {
  return "hello " + name;
}
`;

const viewerOf = (page: Page) => page.getByRole("dialog").first();
const open = async (page: Page, name: string) => line(page, name).getByRole("link").click();

test("Markdown as it is meant, and as it is written", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "Trip.md": list });
  await page.reload();
  await open(page, "Trip.md");
  const viewer = viewerOf(page);
  await expect(viewer.getByRole("heading", { name: "Trip", exact: true })).toBeVisible();
  await expect(viewer.getByRole("checkbox").first()).toBeChecked();
  await expect(viewer.getByRole("cell", { name: "The sea" })).toBeVisible();
  await expect(viewer.getByRole("link", { name: "a map" })).toHaveAttribute("rel", /noreferrer/);
  // Nothing in it runs, and nobody outside learns who reads it.
  await expect(viewer.getByRole("link", { name: "this" })).toHaveCount(0);
  await expect(viewer.getByText("<img src=x onerror=alert(1)>")).toBeVisible();
  await expect(viewer.locator(".written img")).toHaveCount(0);
  await checkScreen(page);
  await viewer.getByRole("button", { name: "Show as plain text" }).click();
  await expect(viewer.getByText("- [x] Book the boat")).toBeVisible();
});

test("code has numbers and colours", async ({ browser }) => {
  const { page } = await newPerson(browser);
  const long = Array.from({ length: 20_000 }, (_, at) => `const line${at} = ${at};`).join("\n");
  await putFiles(page, {
    "hello.ts": code,
    "long.ts": long,
    "data.json": `{ "rent": 950, "paid": true }`,
  });
  await page.reload();
  await open(page, "data.json");
  await expect(viewerOf(page).locator(".cm-line span").first()).toBeVisible();
  await checkScreen(page);
  await page.keyboard.press("ArrowRight");
  const viewer = viewerOf(page);
  await expect(viewer.locator(".cm-lineNumbers")).toContainText("4");
  await expect(viewer.locator(".cm-line span").first()).toBeVisible(); // a colour
  await expect(viewer.locator(".cm-content")).toHaveAttribute("contenteditable", "false");
  await checkScreen(page);

  await page.keyboard.press("ArrowRight");
  await expect(viewer.getByText("const line0 =")).toBeVisible();
  await page.keyboard.press("End");
  await expect(viewer.getByText("const line19999 =")).toBeVisible();
  // The browser only finds what is drawn, so the search is ours.
  await viewer.locator(".cm-scroller").press("ControlOrMeta+f");
  await viewer.getByRole("searchbox").pressSequentially("line777");
  const found = viewer.getByRole("search").getByRole("status");
  await expect(found).toHaveText("1 of 11");
  await expect(viewer.locator(".cm-line", { hasText: "const line777 =" })).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(found).toHaveText("2 of 11");
  await expect(viewer.getByRole("textbox", { name: "Replace with" })).toHaveCount(0);
  await checkScreen(page);
  await viewer.getByRole("button", { name: "Search in this file" }).click();
  await expect(viewer.getByRole("searchbox")).toHaveCount(0);
});

test("a text is written here, and every save is a version", async ({ browser }) => {
  const { page } = await newPerson(browser);
  await putFiles(page, { "List.txt": "bread\r\nmilk" });
  await page.reload();
  await open(page, "List.txt");
  const viewer = viewerOf(page);
  await viewer.getByRole("button", { name: "Edit", exact: true }).click();
  const editor = page.getByRole("textbox", { name: "List.txt" });
  const save = page.getByRole("button", { name: "Save", exact: true });
  await expect(save).toBeDisabled();
  await editor.press("ControlOrMeta+End");
  await editor.press("Enter");
  // On Android the editor waits a moment for what the keyboard does with Enter. Nobody types faster.
  await expect(editor.locator(".cm-line")).toHaveCount(3);
  await editor.pressSequentially("olives");
  await checkScreen(page);
  await save.click();
  await expect(viewer.getByText("Saved", { exact: true })).toBeVisible();
  const read = async () => {
    const { me } = await (await page.request.get("/api/start")).json();
    const { items } = await (await page.request.get(`/api/folders/${me.folder}`)).json();
    return (await page.request.get(`/api/files/${items[0].id}/content`)).text();
  };
  expect(await read()).toBe("bread\r\nmilk\r\nolives"); // still a file from Windows

  // Nobody loses what they wrote by leaving.
  await editor.pressSequentially(", figs");
  await page.goBack();
  await page.getByRole("button", { name: "Keep editing" }).click();
  await editor.press("Escape");
  await page.getByRole("button", { name: "Keep editing" }).click();
  await editor.press("ControlOrMeta+s");
  await expect.poll(read).toContain("olives, figs");

  // Whoever closes it while it is saved waits for that.
  await editor.press("ControlOrMeta+f");
  await page.getByRole("searchbox", { name: "Search in this file" }).pressSequentially("figs");
  await page.getByRole("textbox", { name: "Replace with" }).fill("nuts, figs");
  await page.getByRole("button", { name: "Replace all" }).click();
  await page.getByRole("searchbox", { name: "Search in this file" }).press("Escape");
  await page.route("**/content?version=*", async (route) => {
    if (route.request().method() === "PUT") await new Promise((done) => setTimeout(done, 700));
    await route.continue();
  });
  await editor.press("ControlOrMeta+s");
  await editor.press("Escape");
  await expect(editor).toHaveCount(0);
  await page.unrouteAll({ behavior: "wait" });
  await expect.poll(read).toContain("olives, nuts, figs");
  await viewer.getByRole("button", { name: "Edit", exact: true }).click();
  await expect(editor).toBeVisible();
  await page.getByRole("button", { name: "Close" }).first().click();
  await expect(viewer.getByText("olives, nuts, figs")).toBeVisible();

  // Somebody else is faster. Both are kept.
  await viewer.getByRole("button", { name: "Edit", exact: true }).click();
  await editor.press("ControlOrMeta+End");
  await editor.pressSequentially("!");
  await putFiles(page, { "List.txt": "only cake" });
  await save.click();
  await expect(page.getByText("Somebody else saved this file")).toBeVisible();
  await checkScreen(page);
  await page.getByRole("button", { name: "Save mine" }).click();
  await expect.poll(read).toContain("olives, nuts, figs!");
  await page.getByRole("button", { name: "Close" }).first().click();
  await viewer.getByRole("button", { name: "Close" }).first().click();
  await choose(page, "List.txt", "Versions");
  await expect(page.getByRole("dialog").getByRole("listitem")).toHaveCount(6);
});
