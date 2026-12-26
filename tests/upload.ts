// Uploads many small files like the website does: bun tests/upload.ts <address> <cookie>
const [url, cookie] = process.argv.slice(2);
const [FILES, BYTES, AT_ONCE, SECONDS] = [256, 4096, 8, 10];

const ask = async (path: string, body?: BodyInit) => {
  const headers = { cookie, origin: url!, "sec-fetch-site": "same-origin" } as Record<string, string>;
  if (typeof body === "string") headers["content-type"] = "application/json";
  const answer = await fetch(url + path, { method: body ? "POST" : "GET", headers, body });
  if (!answer.ok) throw new Error(`${path}: ${answer.status} ${await answer.text()}`);
  return answer.json();
};

const [{ folder }] = await ask("/api/drives");
const run = crypto.randomUUID();
const bytes = crypto.getRandomValues(new Uint8Array(BYTES));
let [next, done] = [0, 0];
const times: number[] = [];

const bundle = (number: number) => {
  const names = Array.from({ length: FILES }, (_, n) => `${run}/${number}/${n}.bin`);
  const form = new FormData();
  form.append("files", JSON.stringify(names.map((path) => ({ path }))));
  for (const n of names.keys()) {
    const file = bytes.slice(); // every file is different, so each one has to be saved
    new DataView(file.buffer).setFloat64(0, number * FILES + n);
    form.append("file", new Blob([file]));
  }
  return form;
};

const begin = performance.now();
const upload = async () => {
  while (performance.now() - begin < SECONDS * 1000) {
    const form = bundle(next++);
    const start = performance.now();
    const saved = await ask(`/api/folders/${folder}/files`, form);
    times.push(performance.now() - start);
    done += saved.filter((file: { problem: unknown }) => !file.problem).length;
  }
};
await Promise.all(Array.from({ length: AT_ONCE }, upload));
const seconds = (performance.now() - begin) / 1000;
times.sort((a, b) => a - b);
const slow = times[Math.floor(times.length * 0.99)]!;
const good = done === next * FILES && done / seconds >= 5000;
console.log(
  good ? "ok " : "BAD",
  `${Math.round(done / seconds)} new files of 4 KB a second, ${AT_ONCE} bundles at once,`,
  `99 % of them within ${Math.round(slow)} ms`,
);
process.exit(good ? 0 : 1);
