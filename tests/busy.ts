// Uses Raff like eight people at once, and remembers exactly what Raff said is saved.
//   bun tests/busy.ts <address> <cookie> <seconds> [file for every state]
//
// Everything may break in the middle of something: the connection, the server, the power. Then it
// waits until Raff is back and looks what is there. Only two things are right: all of what it just
// asked for has happened, or nothing of it.
//
//   bun tests/busy.ts compare <address> <cookie> <file> <from> <to>
//
// After a restore: is everybody's folder what it was at one moment between these two times?
import { SQL } from "bun";
import { appendFileSync, readFileSync, writeFileSync } from "node:fs";

type File = { path: string; hash: string };
type Files = Map<string, File>; // by ID
type State = { who: number; root: string; from: number; to: number; files: string };

const args = process.argv.slice(2);
const isCompare = args[0] === "compare" && args.shift();
const [url, cookie] = args as [string, string];
const PEOPLE = 8;
/** Only if somebody kills Raff: see `breaksOff`. */
const database = process.env.RAFF__DATABASE__URL;
const postgres = database && new SQL(database, { max: 1 });
const counts = { done: 0, broken: 0, full: 0, files: 0, bytes: 0 };

const pick = <T>(from: T[]) => from[Math.floor(Math.random() * from.length)]!;
const chance = (percent: number) => Math.random() * 100 < percent;
const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));
const hashOf = (bytes: BufferSource) => new Bun.CryptoHasher("sha256").update(bytes).digest("hex");
const some = (bytes: number) => crypto.getRandomValues(new Uint8Array(bytes));

/** The server was not there, or it went away in the middle. Nobody knows what it did. */
class Broken extends Error {}
/** Raff is killed, but Postgres still ends what it was told to do. Only then it is clear what is there. */
const breaksOff = async (why: string) => {
  const since = new Date();
  const isOver = async () => {
    const late = await postgres!`select from pg_stat_activity
      where datname = current_database() and xact_start < ${since}`.catch(() => null);
    return late?.length === 0;
  };
  while (postgres && !(await isOver())) await sleep(10);
  return new Broken(why);
};
class Wrong extends Error {}

const ask = async (method: string, path: string, body?: BodyInit | object, more?: HeadersInit) => {
  const headers = new Headers({ cookie, origin: url, "sec-fetch-site": "same-origin", ...more });
  if (body && Object.getPrototypeOf(body) === Object.prototype) {
    headers.set("content-type", "application/json");
    body = JSON.stringify(body);
  }
  let answer: Response;
  let bytes: ArrayBuffer;
  try {
    const signal = AbortSignal.timeout(60_000);
    answer = await fetch(url + path, { method, headers, body: body as BodyInit, signal });
    bytes = await answer.arrayBuffer();
  } catch (error) {
    throw await breaksOff(String(error));
  }
  if (answer.status === 507) counts.full++;
  if (answer.status >= 500) throw await breaksOff(`${answer.status} ${new TextDecoder().decode(bytes)}`);
  return { status: answer.status, headers: answer.headers, bytes };
};

const must = async (...what: Parameters<typeof ask>) => {
  const answer = await ask(...what);
  const text = new TextDecoder().decode(answer.bytes);
  if (answer.status >= 400) throw new Wrong(`${what[0]} ${what[1]}: ${answer.status} ${text}`);
  return { headers: answer.headers, json: text ? JSON.parse(text) : null };
};

const isBack = async () => {
  for (const start = Date.now(); Date.now() - start < 60_000; await sleep(20)) {
    const answer = await fetch(`${url}/readyz`).catch(() => null);
    if (answer?.ok) return;
  }
  throw new Wrong("Raff did not come back within a minute");
};

/** Only for looking at something: tries until it works. */
const patient = async <T>(action: () => Promise<T>): Promise<T> => {
  for (;;) {
    try {
      return await action();
    } catch (error) {
      if (!(error instanceof Broken)) throw error;
      counts.broken++;
      await isBack();
    }
  }
};

/** Everything below a folder: the files, and the folders by their path. */
const look = (root: string) => patient(() => lookOnce(root));
const lookOnce = async (root: string) => {
  const files: Files = new Map();
  const folders = new Map([["", root]]);
  for (const [above, id] of folders) {
    let next: string | null = "";
    while (next !== null) {
      const { json } = await must("GET", `/api/folders/${id}?most=1000${next}`);
      for (const item of json.items) {
        const path = above + item.name;
        if (item.isFolder) folders.set(`${path}/`, item.id);
        else files.set(item.id, { path, hash: "" });
      }
      next = json.next && `&after=${json.next}`;
    }
  }
  const all = [...files];
  const hashes = async () => {
    for (let next = all.pop(); next; next = all.pop()) {
      const { headers } = await must("HEAD", `/api/files/${next[0]}/content`);
      next[1].hash = headers.get("etag")!.slice(1, -1);
    }
  };
  await Promise.all(Array.from({ length: 4 }, hashes));
  return { files, folders };
};

/** One line for every file. Of a new one the ID can be missing. */
const lines = (files: Files, others: Files) =>
  [...files]
    .map(([id, { path, hash }]) => `${others.has(id) ? id : "new"} ${path} ${hash}`)
    .sort()
    .join("\n");
const isSame = (one: Files, two: Files) => lines(one, two) === lines(two, one);
/** What is different, for the report. */
const difference = (found: Files, wanted: Files) => {
  const [one, two] = [lines(found, wanted).split("\n"), lines(wanted, found).split("\n")];
  const [more, less] = [one.filter((l) => !two.includes(l)), two.filter((l) => !one.includes(l))];
  return [...more.map((line) => `  found   ${line}`), ...less.map((line) => `  missing ${line}`)].join("\n");
};
const asText = (files: Files) => [...files.values()].map((f) => `${f.path} ${f.hash}`).sort().join("\n");

if (isCompare) {
  const [file, from, to] = args.slice(2) as [string, string, string];
  const states = readFileSync(file, "utf8").trim().split("\n");
  const known = states.map((line) => JSON.parse(line) as State);
  let bad = 0;
  for (let who = 0; who < PEOPLE; who++) {
    const mine = known.filter((state) => state.who === who);
    const right = mine.filter((state) => state.from <= Number(to) && state.to >= Number(from));
    const now = asText((await look(mine[0]!.root)).files);
    if (right.some((state) => state.files === now)) continue;
    bad++;
    const when = mine.findLast((state) => state.files === now);
    console.log(`BAD the folder of person ${who} is ${when ? "from another time" : "like it never was"}`);
  }
  if (!bad) console.log(`ok  all ${PEOPLE} folders are what they were in the moment of the backup`);
  process.exit(bad);
}

const [seconds, file] = args.slice(2) as [string, string | undefined];
if (file) writeFileSync(file, "");
let end = Date.now() + Number(seconds) * 1000;
process.on("SIGTERM", () => (end = 0)); // that was enough
const drives = (await patient(() => must("GET", "/api/drives"))).json;
const tops: string[] = drives.map((drive: { folder: string }) => drive.folder);
const NAMES = Array.from({ length: 12 }, (_, n) => `file ${n}`);
const FOLDERS = ["", "a/", "a/b/", "c/"];
const REPEATED = Array.from({ length: 4 }, () => some(5000)); // the same bytes in many files
/** Files that are a text have a word that is in no other text, by the hash of the file. */
const words = new Map<string, string>();
/** The word of every text that is there at the end, and the ID of its file. */
const there = new Map<string, string>();
const written = () => {
  const word = `word${crypto.randomUUID().slice(0, 13).replace("-", "x")}`;
  const content = new TextEncoder().encode(`Once upon a time ${word} went out.\n`.repeat(20));
  words.set(hashOf(content), word);
  return content;
};

/** The search finds every text that is there, and nothing that is gone. */
const search = async () => {
  const find = async (word: string) =>
    (await patient(() => must("GET", `/api/search/inside?text=${word}`))).json;
  // With a disk that is full every few seconds it takes long, but it always goes on.
  for (let [fewest, since] = [Infinity, Date.now()]; ; await sleep(200)) {
    const { unread } = await find("word");
    if (!unread) break;
    if (unread < fewest) [fewest, since] = [unread, Date.now()];
    if (Date.now() - since > 60_000) throw new Wrong(`for a minute no file was read, ${unread} are left`);
  }
  const gone = [...words.values()].filter((word) => !there.has(word)).slice(-200);
  for (const word of [...there.keys(), ...gone]) {
    const found = (await find(word)).files.map((file: { id: string }) => file.id);
    const wanted = there.has(word) ? [there.get(word)] : [];
    if (String(found) !== String(wanted)) {
      throw new Wrong(`the search for ${word} finds "${found}" and not "${wanted}"`);
    }
  }
};

const person = async (who: number) => {
  const begin = () => must("POST", `/api/folders/${tops[0]}/folders`, { name: crypto.randomUUID() });
  const root = (await patient(begin)).json.id;
  let top = 0;
  let now: Files = new Map();
  let since = Date.now();
  const trash: [string, File][] = [];

  /** Asks for something that leads to `next`. It returns the IDs of new files, by their path. */
  const change = async (next: Files, action: () => Promise<Map<string, string> | void>) => {
    const start = Date.now();
    let ids: Map<string, string> | void = undefined;
    try {
      ids = await action();
    } catch (error) {
      if (!(error instanceof Broken)) throw error;
      counts.broken++;
      const { files } = await look(root);
      if (!isSame(files, now) && !isSame(files, next)) {
        const text = `than before:\n${difference(files, now)}\nthan wanted:\n${difference(files, next)}`;
        throw new Wrong(`after "${error.message}" something else is there\n${text}`);
      }
      next = files;
    }
    if (ids) next = new Map([...next].map(([id, file]) => [checked(id, ids.get(file.path)), file]));
    const state: State = { who, root, from: since, to: Date.now(), files: asText(now) };
    if (file) appendFileSync(file, JSON.stringify(state) + "\n");
    [now, since] = [next, start];
    counts.done++;
  };

  /** A file that was there before keeps its ID. If not, the old one was gone. */
  const checked = (id: string, saved?: string) => {
    if (saved && !id.startsWith("new ") && saved !== id) throw new Wrong(`${id} was not there any more`);
    return saved ?? id;
  };

  /** With these files saved there. */
  const withSaved = (saved: Map<string, string>) => {
    const next = new Map([...now].filter(([, file]) => !saved.has(file.path)));
    const known = new Map([...now].map(([id, file]) => [file.path, id]));
    for (const [path, hash] of saved) next.set(known.get(path) ?? `new ${path}`, { path, hash });
    return next;
  };

  const smallFiles = async () => {
    const bytes = new Map<string, Uint8Array<ArrayBuffer>>();
    const repeated = chance(20) ? 100 : 30; // if all are there already, the new file is not needed
    for (let n = Math.ceil(Math.random() * 12); n > 0; n--) {
      const text = chance(30) && written();
      const content = chance(repeated) ? pick(REPEATED) : some(Math.floor(Math.random() * 20_000));
      bytes.set(pick(FOLDERS) + pick(NAMES), text || content);
    }
    const form = new FormData();
    form.append("files", JSON.stringify([...bytes.keys()].map((path) => ({ path }))));
    for (const content of bytes.values()) form.append("file", new Blob([content]));
    await change(withSaved(new Map([...bytes].map(([path, content]) => [path, hashOf(content)]))), async () => {
      const { json } = await must("POST", `/api/folders/${root}/files`, form);
      const problem = json.find((file: { problem?: string }) => file.problem);
      if (problem) throw new Wrong(JSON.stringify(problem));
      return new Map([...bytes.keys()].map((path, n) => [path, json[n].id]));
    });
    counts.files += bytes.size;
    counts.bytes += [...bytes.values()].reduce((all, content) => all + content.length, 0);
  };

  /** In pieces, with connections that break on purpose. */
  const bigFile = async () => {
    const path = pick(FOLDERS) + pick(NAMES);
    const content = some(200_000 + Math.floor(Math.random() * 3_000_000));
    const tus = { "tus-resumable": "1.0.0" };
    const about = { "upload-length": `${content.length}`, "upload-metadata": `path ${btoa(path)}` };
    let place = "";
    try {
      const begun = await must("POST", `/api/folders/${root}/uploads`, undefined, { ...tus, ...about });
      place = begun.headers.get("location")!;
    } catch (error) {
      if (!(error instanceof Broken)) throw error;
      return; // it never began
    }
    let [here, id] = [0, ""];
    const send = async (last: number) => {
      const kind = { "content-type": "application/offset+octet-stream", "upload-offset": `${here}` };
      const { headers } = await must("PATCH", place, content.subarray(here, last), { ...tus, ...kind });
      here = Number(headers.get("upload-offset"));
      id = headers.get("raff-file") ?? "";
    };
    while (here < content.length) {
      const last = here + Math.ceil(Math.random() * 1_500_000);
      if (last >= content.length) break;
      try {
        await send(last);
      } catch (error) {
        if (!(error instanceof Broken)) throw error;
        counts.broken++;
        const { headers } = await patient(() => must("HEAD", place, undefined, tus));
        const really = Number(headers.get("upload-offset"));
        if (really < here) throw new Wrong(`it said ${here} bytes are here, and now only ${really}`);
        here = really;
      }
    }
    // Only the last piece makes a file of it.
    await change(withSaved(new Map([[path, hashOf(content)]])), async () => {
      await send(content.length);
      if (!id) throw new Wrong("all bytes are here, but there is no file");
      return new Map([[path, id]]);
    });
    counts.files++;
    counts.bytes += content.length;
  };

  const toTrash = async () => {
    const [id, file] = pick([...now]);
    const next = new Map(now);
    next.delete(id);
    await change(next, async () => void (await must("DELETE", `/api/items/${id}`)));
    if (!now.has(id)) trash.push([id, file]);
  };

  const outOfTrash = async () => {
    const [[id, file]] = trash.splice(Math.floor(Math.random() * trash.length), 1) as [[string, File]];
    let answer: Awaited<ReturnType<typeof ask>>;
    try {
      answer = await ask("POST", `/api/items/${id}/restore`);
    } catch (error) {
      if (!(error instanceof Broken)) throw error;
      answer = await patient(() => ask("GET", `/api/files/${id}/versions`));
    }
    // Somebody else emptied the trash, or it went back to another folder: its own one was moved.
    const { files } = await look(root);
    const back = files.get(id);
    if (answer.status >= 400 && ![403, 404].includes(answer.status)) throw new Wrong(`${answer.status}`);
    // Then it is at the top of the drive that it was deleted from, and nobody touches it there.
    const word = !back && answer.status < 400 && words.get(file.hash);
    if (word) there.set(word, id);
    await change(back ? new Map(now).set(id, { ...file, path: back.path }) : now, async () => {});
  };

  const otherName = async () => {
    const [id, file] = pick([...now]);
    const { folders } = await look(root);
    const [above, folder] = pick([...folders]);
    const name = pick(NAMES);
    const path = above + name;
    if ([...now.values()].some((other) => other.path === path)) return;
    const next = new Map(now).set(id, { ...file, path });
    await change(next, async () => void (await must("PATCH", `/api/items/${id}`, { name, folder })));
  };

  const olderVersion = async () => {
    const [id, file] = pick([...now]);
    const versions = (await must("GET", `/api/files/${id}/versions`)).json;
    const old = versions.filter((version: { isNewest: boolean }) => !version.isNewest);
    if (!old.length) return;
    const version = pick(old as { id: string }[]).id;
    const { status, headers } = await ask("HEAD", `/api/files/${id}/content?version=${version}`);
    if (status === 404) return; // its days are over
    const next = new Map(now).set(id, { ...file, hash: headers.get("etag")!.slice(1, -1) });
    await change(next, async () => {
      const { status } = await ask("POST", `/api/files/${id}/versions/${version}/restore`);
      if (status === 404) next.set(id, file);
      else if (status !== 204) throw new Wrong(`cannot restore a version: ${status}`);
    });
  };

  const otherDrive = async () => {
    const other = (top + 1) % tops.length;
    await change(now, async () => void (await must("PATCH", `/api/items/${root}`, { folder: tops[other] })));
    top = tops.indexOf((await patient(() => must("GET", `/api/folders/${root}`))).json.way[0].id);
  };

  const emptyTrash = async () => {
    await change(now, async () => void (await must("DELETE", `/api/drives/${drives[top].id}/trash`)));
  };

  const download = async ([id, file] = pick([...now])) => {
    const { status, bytes } = await patient(() => ask("GET", `/api/files/${id}/content`));
    if (status !== 200 || hashOf(bytes) !== file.hash) throw new Wrong(`${file.path} is damaged`);
  };

  const lookAround = async () => {
    const { files } = await look(root);
    if (!isSame(files, now)) {
      throw new Wrong(`something changed by itself\n${difference(files, now)}`);
    }
  };

  while (Date.now() < end) {
    try {
      if (!now.size || chance(30)) await smallFiles();
      else if (chance(15)) await bigFile();
      else if (chance(20)) await toTrash();
      else if (trash.length && chance(20)) await outOfTrash();
      else if (chance(20)) await otherName();
      else if (chance(20)) await olderVersion();
      else if (chance(5)) await otherDrive();
      else if (chance(5)) await emptyTrash();
      else if (chance(20)) await lookAround();
      else await download();
    } catch (error) {
      if (!(error instanceof Broken)) throw error;
      counts.broken++; // while it only looked at something
      await isBack();
    }
  }
  await isBack();
  await lookAround();
  for (const file of now) await download(file);
  for (const [id, { hash }] of now) if (words.has(hash)) there.set(words.get(hash)!, id);
  const state: State = { who, root, from: since, to: Date.now(), files: asText(now) };
  if (file) appendFileSync(file, JSON.stringify(state) + "\n");
};

try {
  await Promise.all(Array.from({ length: PEOPLE }, (_, who) => person(who)));
  await search();
} catch (error) {
  console.log(`BAD ${error instanceof Wrong ? error.message : (error as Error).stack}`);
  process.exit(1);
}
const { done, broken, full, files, bytes } = counts;
const megabytes = Math.round(bytes / 1024 / 1024);
console.log(
  `ok  ${PEOPLE} people changed something ${done} times and saved ${files} files (${megabytes} MB),`,
  `${broken} times it broke off in the middle, ${full} times the disk was full,`,
  "everything that was confirmed is there,",
  `and the search finds all ${there.size} texts`,
);
if (postgres) await postgres.close();
