// Is every language whole? The website, the app and the server each have one file per language, and
// English is the one that all others follow. Run it with `bun tests/languages.ts`.
import { existsSync, readdirSync, readFileSync } from "node:fs";

const APP = "android/app/src/main/res";
const wrong: string[] = [];
const read = (path: string) => readFileSync(`${import.meta.dir}/../${path}`, "utf8");

/** What stands for something else: `{name}` in the website and the server, `%1$s` in the app. */
const places = (text: string) => [...new Set(text.match(/\{\w+\}|%\d\$[^a-z]*[a-z]/g))].sort().join(" ");

/** The kinds of numbers that a language has: English "one" and "other", Arabic six of them. */
const kinds = (language: string) => new Intl.PluralRules(language).resolvedOptions().pluralCategories;

/** One text, or one for every kind of number. */
type Texts = Map<string, Map<string, string>>;

function website(language: string): Texts {
  const all: Record<string, string | { match: Record<string, string> }[]> = JSON.parse(
    read(`web/messages/${language}.json`),
  );
  return new Map(
    Object.entries(all).map(([key, value]) => {
      if (typeof value === "string") return [key, new Map([["", value]])];
      const each = Object.entries(value[0]!.match);
      return [key, new Map(each.map(([kind, text]) => [kind.split("=")[1]!.replace("*", ""), text]))];
    }),
  );
}

function server(language: string): Texts {
  const all: Record<string, string> = JSON.parse(read(`server/api/languages/${language}.json`));
  return new Map(Object.entries(all).map(([key, value]) => [key, new Map([["", value]])]));
}

function app(language: string): Texts {
  const file = read(`${APP}/values${language === "en" ? "" : `-${language}`}/strings.xml`);
  const texts: Texts = new Map();
  for (const [, key, rest, text] of file.matchAll(/<string name="(\w+)"([^>]*)>(.*?)<\/string>/gs))
    if (!rest!.includes("translatable")) texts.set(key!, new Map([["", text!]]));
  for (const [, key, items] of file.matchAll(/<plurals name="(\w+)">(.*?)<\/plurals>/gs)) {
    const each = [...items!.matchAll(/<item quantity="(\w+)">(.*?)<\/item>/gs)];
    texts.set(key!, new Map(each.map(([, kind, text]) => [kind!, text!])));
  }
  for (const [key, all] of texts)
    for (const text of all.values())
      if (/(?<!\\)'/.test(text)) wrong.push(`app ${language}: ${key} needs \\' instead of '`);
  if (texts.get("language")?.get("") !== language) wrong.push(`app ${language}: "language" is not ${language}`);
  return texts;
}

/** The website calls its texts by name, and JavaScript keeps some names for itself. */
for (const key of website("en").keys())
  try {
    new Function(`const ${key} = 1`);
  } catch {
    wrong.push(`website: a text cannot be called "${key}"`);
  }

const languages = readdirSync(`${import.meta.dir}/../web/messages`).map((file) => file.slice(0, -5));
for (const [name, of] of Object.entries({ website, server, app })) {
  const english = of("en");
  for (const language of languages) {
    const missing = { website: "web/messages", server: "server/api/languages", app: "" }[name];
    const path = missing ? `${missing}/${language}.json` : `${APP}/values-${language}/strings.xml`;
    if (language !== "en" && !existsSync(`${import.meta.dir}/../${path}`)) {
      wrong.push(`${path} is missing`);
      continue;
    }
    const texts = of(language);
    for (const key of texts.keys())
      if (!english.has(key)) wrong.push(`${name} ${language}: ${key} is not in English`);
    for (const [key, original] of english) {
      const text = texts.get(key);
      if (!text) wrong.push(`${name} ${language}: ${key} is missing`);
      else if (original.has("")) {
        if (places(text.get("") ?? "") !== places(original.get("")!))
          wrong.push(`${name} ${language}: ${key} needs ${places(original.get("")!) || "no places"}`);
      } else {
        for (const kind of kinds(language))
          if (!text.has(kind)) wrong.push(`${name} ${language}: ${key} has no text for "${kind}"`);
        for (const [kind, one] of text) {
          if (!kinds(language).includes(kind as Intl.LDMLPluralRule))
            wrong.push(`${name} ${language}: ${key} has "${kind}", which this language does not know`);
          // "One file" does not need the number, all others do.
          const needed = places(original.get("other")!);
          const any = places([...original.values()].join(" "));
          const more = places(one).split(" ").some((place) => place && !any.includes(place));
          if (more || (kind === "other" && places(one) !== needed))
            wrong.push(`${name} ${language}: ${key} (${kind}) needs ${needed}`);
        }
      }
    }
  }
}

// Whatever the server says to people has to be in its list, or it stays English.
const known = new Set(server("en").keys());
const said =
  /ApiError::(?!internal)[a-z_]+\(\s*"([^"]+)"|StatusCode::[A-Z_]+,\s*"([^"]+)"|\bsay\(\s*"([^"]+)"|(?:format!\(|Some\(|=>|text =)\s*"([^"]+[.])"|"([A-Z][^"]+[.])"\.(?:into|to_owned)\(\)/g;
/** These only write into the terminal of whoever runs the server, or are the tests of a file. */
const terminal = ["main.rs", "import.rs", "export.rs", "migrate.rs"];
/** Only a broken program hears these. */
const silent = [/SHA-256/, /list of files/, /Which file/, /bytes/, /does not go on there/, /not installed/, /works here/, /a number/, /not that long/, /too slow/];
/** `{MOST}` in the code can be `{most}` in the list: only what is around it counts. */
const around = (text: string) => text.replaceAll(/\{[^}]*\}/g, "{}");
const all = new Set([...known].map(around));
for (const folder of ["server/api/src", "server/helper/src"])
  for (const file of readdirSync(`${import.meta.dir}/../${folder}`)) {
    if (!file.endsWith(".rs") || terminal.includes(file)) continue;
    const [code] = read(`${folder}/${file}`).split("#[cfg(test)]");
    for (const [, ...found] of code!.matchAll(said)) {
      const text = found.find(Boolean)!;
      if (!all.has(around(text)) && !silent.some((one) => one.test(text)))
        wrong.push(`server: "${text}" (${file}) is not in server/api/languages/en.json`);
    }
  }

// The page chooses the language before the app itself is there.
const chosen = read("web/src/app.html").match(/data-languages="([^"]*)"/)?.[1];
if (chosen !== languages.sort().join(" ")) wrong.push(`web/src/app.html needs data-languages="${languages.join(" ")}"`);

for (const one of wrong) console.error(`error: ${one}`);
if (wrong.length) process.exit(1);
console.log(`${languages.length} languages are whole`);
