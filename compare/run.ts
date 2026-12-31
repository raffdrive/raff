/**
 * Measures Raff and three others the way a person meets them: it opens their websites in a browser, uploads there,
 * and watches the memory of their containers. One server runs at a time, three rounds, and the middle one counts.
 *
 *   cd web && bun install && bunx playwright install chromium && cd ..
 *   NODE_PATH=web/node_modules taskset -c 4-7 bun compare/run.ts [only this one] ...
 */
import { mkdirSync, readFileSync, rmSync } from "node:fs";
import { cpus, release, totalmem } from "node:os";
import { $ } from "bun";
import { chromium, type Locator, type Page } from "playwright";

const only = process.argv.slice(2);
const rounds = 3;
const password = "Compare-2027-raff";
const files = `${import.meta.dir}/files`;
process.chdir(import.meta.dir);

interface Server {
  address: string;
  logIn(page: Page): Promise<unknown>;
  /** Uses the button of the page for uploading. */
  upload(page: Page, what: "folder" | "file", path: string): Promise<unknown>;
  /** How many of the small files really arrived. */
  count(page: Page, folder: string): Promise<number>;
  /** How many bytes of a file at the top really arrived. */
  size(page: Page, file: string): Promise<number>;
}

/** Clicks what makes the browser ask for files, and answers it. */
async function pick(page: Page, button: Locator, path: string) {
  const asked = page.waitForEvent("filechooser");
  await button.click();
  await (await asked).setFiles(path);
}

/** The windows that greet somebody only once. */
async function closeWelcome(page: Page) {
  const button = page.getByRole("dialog").getByRole("button", { name: /^(Skip|Close)$/ }).first();
  const comes = () => button.waitFor({ timeout: 5000 }).then(() => true, () => false);
  while (await comes()) await button.click();
  await page.keyboard.press("Escape");
}

const inside = (container: string, ...command: string[]) =>
  $`docker compose exec -T ${container} ${command}`.text().then((text) => text.trim());

const servers: Record<string, Server> = {
  raff: {
    address: "http://localhost:9101/",
    async logIn(page) {
      await page.waitForURL(/setup|login/);
      if (page.url().includes("setup")) {
        const log = await $`docker compose logs raff`.text();
        await page.getByLabel("Setup code").fill(/[0-9a-f]{5}-[0-9a-f]{5}/.exec(log)?.[0] ?? "");
        await page.getByLabel("Name").fill("Sam");
      }
      await page.getByLabel("Email").fill("sam@example.com");
      await page.getByLabel("Password", { exact: true }).fill(password);
      await page.getByRole("button", { name: /^(Create account|Log in)$/ }).click();
      await page.getByRole("heading", { name: "My files" }).waitFor();
    },
    async upload(page, what, path) {
      await page.getByRole("button", { name: "Upload", exact: true }).click();
      await pick(page, page.getByRole("menuitem", { name: what === "folder" ? "Upload folder" : "Upload files" }), path);
    },
    async count(_, folder) {
      const sql = `select count(*) from nodes file join nodes parent on file.parent_id = parent.id
        join nodes top on parent.parent_id = top.id where top.name = '${folder}'`;
      return Number(await inside("raff-postgres", "psql", "-qtAU", "raff", "-c", sql));
    },
    async size(_, file) {
      const sql = `select bytes from nodes where name = '${file}'`;
      return Number(await inside("raff-postgres", "psql", "-qtAU", "raff", "-c", sql));
    },
  },
  nextcloud: {
    address: "http://localhost:9102/apps/files/",
    async logIn(page) {
      await page.locator("#user").fill("admin");
      await page.locator("#password").fill(password);
      await page.locator("button[type=submit]").first().click();
      await page.waitForURL(/apps/);
      await closeWelcome(page);
    },
    async upload(page, what, path) {
      await page.locator("[data-cy-upload-picker] button").first().click();
      await pick(page, page.getByRole("menuitem", { name: what === "folder" ? "Upload folders" : "Upload files" }), path);
    },
    async count(_, folder) {
      const sql = `select count(*) from oc_filecache where path like 'files/${folder}/%.txt'`;
      return Number(await inside("nextcloud-postgres", "psql", "-qtAU", "nextcloud", "-c", sql));
    },
    size: async (_, file) => Number(await inside("nextcloud", "stat", "-c", "%s", `data/admin/files/${file}`)),
  },
  opencloud: {
    address: "https://localhost:9103/",
    async logIn(page) {
      await page.locator("#oc-login-username").fill("admin");
      await page.locator("#oc-login-password").fill(password);
      await page.locator("button[type=submit]").click();
      await page.waitForURL(/files/);
    },
    async upload(page, what, path) {
      await page.getByRole("button", { name: "New", exact: true }).click();
      await page.locator(`#files-${what}-upload-input`).setInputFiles(path);
    },
    async count(_, folder) {
      return Number(await inside("opencloud", "sh", "-c", `find /var/lib/opencloud -path "*/${folder}/*.txt" | wc -l`));
    },
    async size(_, file) {
      return Number(await inside("opencloud", "sh", "-c", `find /var/lib/opencloud/storage/users -name "${file}" -exec stat -c %s {} +`));
    },
  },
  seafile: {
    address: "http://127.0.0.4/",
    async logIn(page) {
      await page.locator("input[name=login]").fill("admin@example.com");
      await page.locator("input[name=password]").fill(password);
      await page.locator("button[type=submit]").click();
      await closeWelcome(page);
      await page.getByText("My Library", { exact: true }).first().click();
      await page.waitForURL(/library/);
    },
    async upload(page, what, path) {
      await page.locator(".dir-new-btn").first().click();
      const name = what === "folder" ? "Upload Folder" : "Upload Files";
      await pick(page, page.getByRole("menuitem", { name }).last(), path);
    },
    async count(page, folder) {
      const library = new URL(page.url()).pathname.split("/")[2] ?? "";
      const list = await page.request.get(`${this.address}api/v2.1/repos/${library}/dir/?p=/${folder}&recursive=1&t=f`);
      return (await list.text()).split('"type"').length - 1;
    },
    async size(page, file) {
      const library = new URL(page.url()).pathname.split("/")[2] ?? "";
      const list = await page.request.get(`${this.address}api/v2.1/repos/${library}/dir/?p=/`);
      const [, bytes] = new RegExp(`"name": ?"${file}"[^}]*"size": ?(\\d+)`).exec(await list.text()) ?? [];
      return Number(bytes);
    },
  },
};

/** 1,000 text files in 10 folders, 1 to 40 KB, and always the same ones. */
async function makeFiles(folder: string) {
  let seed = 7;
  const random = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
  const words = Array.from({ length: 4000 }, () => (random() * 1e12).toString(36).slice(0, 3 + random() * 6));
  const word = () => words[Math.floor(random() * words.length)];
  for (let n = 0; n < 1000; n++) {
    const text = Array.from({ length: 150 * 40 ** random() }, word).join(" ");
    await Bun.write(`${files}/${folder}/Folder ${n % 10}/${word()} ${n}.txt`, text);
  }
}

/** What the programs of a server hold themselves, in MB, without the files that Linux keeps in memory for them. */
async function memoryOf(name: string) {
  const ids = (await $`docker compose --profile ${name} ps -q`.text()).trim().split("\n");
  return () => {
    const each = ids.map((id) => readFileSync(`/sys/fs/cgroup/system.slice/docker-${id}.scope/memory.stat`, "utf8"));
    const all = each.flatMap((stat) => [...stat.matchAll(/^(?:anon|shmem) (\d+)$/gm)]);
    return all.reduce((sum, [, bytes]) => sum + Number(bytes), 0) / 2 ** 20;
  };
}

/** How long an upload takes, in seconds: until the last answer, after which nothing is sent for 4 seconds. */
async function upload(server: Server, page: Page, what: "folder" | "file", path: string) {
  let [open, last] = [0, 0];
  const saves = (method: string) => !["GET", "HEAD", "OPTIONS"].includes(method);
  const over = (method: string) => {
    if (saves(method)) [open, last] = [open - 1, performance.now()];
  };
  page.on("request", (request) => saves(request.method()) && open++);
  page.on("requestfinished", (request) => over(request.method()));
  page.on("requestfailed", (request) => over(request.method()));
  await $`sync`; // so that nobody waits for the disk to finish something older
  const start = performance.now();
  await server.upload(page, what, path);
  while (!last || open > 0 || performance.now() - last < 4000) {
    if (performance.now() - start > 600_000) throw new Error(`${path} is not finished after 10 minutes`);
    await page.waitForTimeout(100);
  }
  page.removeAllListeners();
  return (last - start) / 1000;
}

async function measure(name: string, server: Server, round: number) {
  const browser = await chromium.launch();
  const like = { viewport: { width: 1280, height: 800 }, ignoreHTTPSErrors: true, locale: "en-US" };
  const context = await browser.newContext(like);
  const page = await context.newPage();
  await page.goto(server.address);
  await server.logIn(page);
  await page.waitForTimeout(5000);
  const home = page.url();

  const memory = await memoryOf(name);
  const idle = memory();
  let peak = idle;
  const watch = setInterval(() => (peak = Math.max(peak, memory())), 100);
  const folder = `Small files ${round}`;
  await makeFiles(folder);
  const small = await upload(server, page, "folder", `${files}/${folder}`);
  const arrived = await server.count(page, folder);
  if (arrived !== 1000) throw new Error(`${name} has only ${arrived} of 1000 files`);
  await page.goto(home);
  await page.waitForTimeout(3000);
  const big = await upload(server, page, "file", `${files}/Big file ${round}.bin`);
  clearInterval(watch);
  const bytes = await server.size(page, `Big file ${round}.bin`);
  if (bytes !== 2 ** 30) throw new Error(`${name} has only ${bytes} bytes of the big file`);

  // A browser that has never been here, but is logged in.
  const visitor = await browser.newContext({ ...like, storageState: await context.storageState() });
  const tab = await visitor.newPage();
  const network = await visitor.newCDPSession(tab);
  await network.send("Network.enable");
  let loadedBytes = 0;
  network.on("Network.loadingFinished", (loaded) => (loadedBytes += loaded.encodedDataLength));
  const start = performance.now();
  await tab.goto(home, { waitUntil: "commit" });
  await tab.getByText(folder).first().waitFor();
  const opens = (performance.now() - start) / 1000;
  await tab.waitForTimeout(3000);
  await browser.close();
  return { small, big, opens, page: loadedBytes / 1e6, idle, peak };
}

type Result = Awaited<ReturnType<typeof measure>>;
const all: Record<string, Result[]> = {};
mkdirSync(files, { recursive: true });
for (let round = 1; round <= rounds; round++) {
  await $`head -c 1G /dev/urandom > ${`${files}/Big file ${round}.bin`}`;
  for (const [name, server] of Object.entries(servers)) {
    if (only.length && !only.includes(name)) continue;
    await $`docker compose --profile ${name} up --detach --wait`.quiet();
    const ready = () => fetch(server.address, { tls: { rejectUnauthorized: false } }).then((answer) => answer.status < 500);
    while (!(await ready().catch(() => false))) await Bun.sleep(1000);
    await Bun.sleep(8000);
    const result = await measure(name, server, round);
    console.log(round, name, JSON.stringify(result));
    (all[name] ??= []).push(result);
    await $`docker compose --profile ${name} stop`.quiet();
  }
}
await $`docker compose --profile "*" down --volumes`.quiet();
rmSync(files, { recursive: true });

const middle = (results: Result[], what: keyof Result) => {
  const sorted = results.map((result) => result[what]).sort((a, b) => a - b);
  return Number(sorted[Math.floor(sorted.length / 2)]?.toPrecision(3));
};
const images = JSON.parse(await $`docker compose --profile "*" config --format json`.text()).services;
const report = {
  day: new Date().toISOString().slice(0, 10),
  computer: `${cpus()[0]?.model}, ${Math.ceil(totalmem() / 2 ** 33) * 8} GB of memory, Linux ${release().split("-")[0]}`,
  servers: Object.fromEntries(
    Object.entries(all).map(([name, results]) => [
      name,
      {
        image: images[name].image,
        small: middle(results, "small"),
        big: middle(results, "big"),
        opens: middle(results, "opens"),
        page: middle(results, "page"),
        idle: middle(results, "idle"),
        peak: middle(results, "peak"),
        rounds: results,
      },
    ]),
  ),
};
await Bun.write("results.json", `${JSON.stringify(report, null, 2)}\n`);
