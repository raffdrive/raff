// Saves 20,000 texts and waits until all of them can be found: bun tests/search.ts <address> <cookie>
const [url, cookie] = process.argv.slice(2);
const [BUNDLES, FILES, WORDS] = [20, 1000, 300];

const ask = async (path: string, body?: BodyInit) => {
  const headers = { cookie, origin: url!, "sec-fetch-site": "same-origin" } as Record<string, string>;
  const answer = await fetch(url + path, { method: body ? "POST" : "GET", headers, body });
  if (!answer.ok) throw new Error(`${path}: ${answer.status} ${await answer.text()}`);
  return answer.json();
};

// As in a real language, a few words are everywhere and most are rare.
const word = () => `w${Math.floor(50_000 * Math.random() ** 4).toString(36)}`;
const text = () => Array.from({ length: WORDS }, word).join(" ");
const [{ folder }] = await ask("/api/drives");
for (let n = 0; n < BUNDLES; n++) {
  const form = new FormData();
  const names = Array.from({ length: FILES }, (_, file) => `Texts/${n}/${file}.txt`);
  form.append("files", JSON.stringify(names.map((path) => ({ path }))));
  for (const _ of names) form.append("file", new Blob([`${text()} the lighthouse`]));
  await ask(`/api/folders/${folder}/files`, form);
}
const start = performance.now();
while ((await ask("/api/search/inside?text=lighthouse")).unread) await Bun.sleep(250);
const minutes = (performance.now() - start) / 60_000;
const speed = Math.round((BUNDLES * FILES) / minutes);
const good = speed >= 3000;
console.log(good ? "ok " : "BAD", `${speed.toLocaleString("en")} new texts are read in a minute`);
process.exit(good ? 0 : 1);
