// Three places decide by the ending of a name what a file is: the website, the app and the database.
// Do all of them know the same endings? Run it with `bun tests/kinds.ts`.
import { readdirSync, readFileSync } from "node:fs";

const WEB = "web/src/lib/files/kinds.ts";
const APP = "android/app/src/main/kotlin/app/raffdrive/files/Kinds.kt";
const TABLES = "server/db/migrations";
const read = (path: string) => readFileSync(`${import.meta.dir}/../${path}`, "utf8");

/** Every kind with its endings, however this language writes them down. */
const all = (text: string, one: RegExp) =>
  new Map([...text.matchAll(one)].map(([, first = "", second = ""]) => [first, second]));
const sorted = (endings = "") => (endings.match(/\w+/g) ?? []).sort().join(" ");

const web = all(read(WEB).split("const kinds")[0]!, /^ {2}(\w+): "([^"]+)"/gm);
const app = all(read(APP).replaceAll(/" \+\s+"/g, ""), /Kind\.(\w+) to "([^"]+)"/g);
const newest = readdirSync(`${import.meta.dir}/../${TABLES}`)
  .sort()
  .map((name) => read(`${TABLES}/${name}`))
  .findLast((text) => text.includes("function what_is("))!;
const tables = new Map(
  [...newest.matchAll(/when ending = (?:any\('\{([^}]+)\}'\)|'(\w+)')\s+then '(\w+)'/g)].map(
    ([, many, single, kind]) => [kind, many ?? single],
  ),
);

const wrong: string[] = [];
if (web.size < 8) wrong.push(`${WEB}: its endings cannot be read any more`);
for (const [kind, endings] of web) {
  const same = sorted(endings);
  if (sorted(app.get(kind[0]!.toUpperCase() + kind.slice(1))) !== same) wrong.push(`${APP}: ${kind}`);
  if (sorted(tables.get(kind)) !== same) wrong.push(`${TABLES}: ${kind}`);
}
if (wrong.length) {
  console.error(`Not the same endings as in ${WEB}:\n${wrong.join("\n")}`);
  process.exit(1);
}
