// The texts for the stores: reads them, says what is too long, and writes them down the way fastlane wants them.
//   bun stores/texts.ts           only looks
//   bun stores/texts.ts write     into stores/out, which is not in git
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";

const here = import.meta.dir;

const stores = ["android", "ios"] as const;
type Store = (typeof stores)[number];
/** Our languages, and what each store calls them. The first is for everybody who speaks none of them. */
const languages = [
  { ours: "en", android: "en-US", ios: "en-US" },
  { ours: "ar", android: "ar", ios: "ar-SA" },
  { ours: "de", android: "de-DE", ios: "de-DE" },
  { ours: "es", android: "es-ES", ios: "es-ES" },
  { ours: "fr", android: "fr-FR", ios: "fr-FR" },
  { ours: "tr", android: "tr-TR", ios: "tr" },
];

/** All texts of a language. What stands under [android] is called "android.…". */
export function load(language: string): Map<string, string> {
  const all = new Map<string, string>();
  const read = (part: object, before = ""): void => {
    for (const [key, value] of Object.entries(part)) {
      if (typeof value === "string") all.set(before + key, value);
      else read(value, `${key}.`);
    }
  };
  read(Bun.TOML.parse(readFileSync(`${here}/texts/${language}.toml`, "utf8")));
  return all;
}

export function text(texts: Map<string, string>, key: string): string {
  const found = texts.get(key);
  if (found === undefined) throw new Error(`A language has no text "${key}"`);
  return found;
}

/** What goes into which file, and how many letters the store takes. */
function files(texts: Map<string, string>, store: Store): Record<string, [text: string, most: number]> {
  const description = text(texts, "description")
    .trim()
    .replaceAll(/\{(\w+)\}/g, (_, name: string) => text(texts, `${store}.${name}`));
  if (store === "android") {
    return {
      title: [text(texts, "title"), 30],
      short_description: [text(texts, "short"), 80],
      full_description: [description, 4000],
      "changelogs/default": [text(texts, "news"), 500],
    };
  }
  return {
    name: [text(texts, "name"), 30],
    subtitle: [text(texts, "subtitle"), 30],
    keywords: [text(texts, "keywords"), 100],
    promotional_text: [text(texts, "promotion"), 170],
    description: [description, 4000],
    release_notes: [text(texts, "news"), 4000],
    support_url: ["https://raffdrive.app/support", 255],
    marketing_url: ["https://raffdrive.app", 255],
    privacy_url: ["https://raffdrive.app/privacy", 255],
  };
}

/** The first bytes of a picture say how large it is. */
function sizeOf(path: string): string {
  const bytes = readFileSync(path);
  if (path.endsWith(".png")) return `${bytes.readUInt32BE(16)}x${bytes.readUInt32BE(20)}`;
  for (let at = 2; at < bytes.length; at += 2 + bytes.readUInt16BE(at + 2)) {
    if ([0xc0, 0xc2].includes(bytes[at + 1]!)) return `${bytes.readUInt16BE(at + 7)}x${bytes.readUInt16BE(at + 5)}`;
  }
  return "unknown";
}

const sizes = { android: "1080x1920", iphone: "1320x2868", ipad: "2064x2752" };
const pictures = (device: string) =>
  existsSync(`${here}/pictures/${device}`)
    ? readdirSync(`${here}/pictures/${device}`).sort().map((name) => `${here}/pictures/${device}/${name}`)
    : [];

function check(): string[] {
  const wrong: string[] = [];
  for (const { ours } of languages) {
    for (const store of stores) {
      for (const [name, [words, most]] of Object.entries(files(load(ours), store))) {
        const length = [...words].length;
        if (!length || length > most) wrong.push(`${ours}, ${store}: ${name} has ${length} letters, of ${most}`);
      }
    }
  }
  for (const [device, size] of Object.entries(sizes)) {
    for (const path of pictures(device)) if (sizeOf(path) !== size) wrong.push(`${path} is ${sizeOf(path)}, not ${size}`);
  }
  if (sizeOf(`${here}/pictures/play/feature.jpg`) !== "1024x500") wrong.push("feature.jpg is not 1024x500");
  if (sizeOf(`${here}/pictures/play/icon.png`) !== "512x512") wrong.push("icon.png is not 512x512");
  return wrong;
}

function write() {
  const out = `${here}/out`;
  rmSync(out, { recursive: true, force: true });
  const link = (from: string, to: string) => {
    mkdirSync(to.replace(/\/[^/]*$/, ""), { recursive: true });
    symlinkSync(from, to);
  };
  for (const language of languages) {
    for (const store of stores) {
      for (const [file, [words]] of Object.entries(files(load(language.ours), store))) {
        const path = `${out}/${store}/${language[store]}/${file}.txt`;
        mkdirSync(path.replace(/\/[^/]*$/, ""), { recursive: true });
        writeFileSync(path, words);
      }
    }
  }
  // Both stores show the English pictures to everybody.
  const play = `${out}/android/en-US/images`;
  link(`${here}/pictures/play/icon.png`, `${play}/icon.png`);
  link(`${here}/pictures/play/feature.jpg`, `${play}/featureGraphic.jpg`);
  for (const path of pictures("android")) link(path, `${play}/phoneScreenshots/${path.split("/").at(-1)}`);
  mkdirSync(`${out}/screenshots/en-US`, { recursive: true });
  for (const device of ["iphone", "ipad"]) {
    for (const path of pictures(device)) link(path, `${out}/screenshots/en-US/${device}-${path.split("/").at(-1)}`);
  }
  writeFileSync(`${out}/ios/copyright.txt`, `${new Date().getFullYear()} Raff Drive`);
  writeFileSync(`${out}/ios/primary_category.txt`, "PRODUCTIVITY");
  writeFileSync(`${out}/ios/secondary_category.txt`, "UTILITIES");
}

if (import.meta.main) {
  const wrong = check();
  if (wrong.length) {
    console.error(wrong.join("\n"));
    process.exit(1);
  }
  if (process.argv.includes("write")) write();
  console.log("The texts and pictures fit into both stores.");
}
