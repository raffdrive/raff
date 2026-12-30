// Writes what the iPhone app does not write itself: what the server answers, from its description,
// and all words, from those of the Android app. `bun made.ts`, and with `--check` it only compares.
import { Glob } from "bun";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";

const root = `${import.meta.dir}/..`;
const read = (path: string) => readFileSync(`${root}/${path}`, "utf8");
const note = "Made by ios/made.ts. Change nothing here.";
const files: Record<string, string> = {};
const known = new Set<string>();

// ---- What the server answers

type Schema = {
  $ref?: string;
  type?: string | string[];
  format?: string;
  enum?: string[];
  items?: Schema;
  oneOf?: Schema[];
  allOf?: Schema[];
  properties?: Record<string, Schema>;
  required?: string[];
  description?: string;
};
const schemas: Record<string, Schema> = JSON.parse(read("web/openapi.json")).components.schemas;

/** Names that Swift, SwiftUI or this app use for something else. */
const taken: Record<string, string> = {
  ...{ Bundle: "SmallFiles", Error: "ServerError", Group: "PeopleGroup", Link: "InviteLink", Listing: "FolderPart" },
  ...{ Menu: "FilterMenu", Login: "LoginBody", Table: "Sheet", Task: "ServerTask" },
};
const nameOf = (ref: string) => {
  const name = ref.split("/").pop()!;
  return taken[name] ?? name;
};

function typeOf(it: Schema): string {
  if (it.$ref) return nameOf(it.$ref);
  if (it.oneOf) {
    const real = it.oneOf.filter((one) => one.type !== "null");
    return typeOf(real[0]!) + (real.length < it.oneOf.length ? "?" : "");
  }
  const types = [it.type].flat().filter((one) => one !== "null");
  const maybe = Array.isArray(it.type) && it.type.includes("null") ? "?" : "";
  const plain = { string: "String", boolean: "Bool", integer: "Int", number: "Double" }[types[0] ?? ""];
  if (types[0] === "array") return `[${typeOf(it.items!)}]${maybe}`;
  if (!plain) throw new Error(`What is ${JSON.stringify(it)}?`);
  return plain + maybe;
}

const about = (text: string | undefined, indent = "") =>
  text ? text.split("\n").map((line) => `${indent}/// ${line}`.trimEnd() + "\n").join("") : "";

function fieldsOf(it: Schema): [name: string, type: string, text?: string][] {
  if (it.$ref) return fieldsOf(schemas[it.$ref.split("/").pop()!]!);
  if (it.allOf) return it.allOf.flatMap(fieldsOf);
  return Object.entries(it.properties ?? {}).map(([name, one]) => {
    const type = typeOf(one);
    const isSure = it.required?.includes(name) || type.endsWith("?");
    return [name, isSure ? type : `${type}?`, one.description ?? one.oneOf?.[0]?.description];
  });
}

const words = new Set(["default", "in", "is", "self", "switch", "case", "public", "private", "where", "for"]);
const safe = (name: string) => (words.has(name) ? `\`${name}\`` : name);

const models = Object.entries(schemas).flatMap(([key, it]) => {
  const name = nameOf(key);
  if (it.enum) {
    // A newer server may know more than this app.
    const cases = it.enum.map((one) => `    case ${safe(one)}\n`).join("");
    return `${about(it.description)}nonisolated enum ${name}: String, Known {\n${cases}    case unknown\n}\n`;
  }
  if (it.type === "string") return `nonisolated typealias ${name} = String\n`;
  if (it.type === "array") return `nonisolated typealias ${name} = ${typeOf(it)}\n`;
  const fields = fieldsOf(it).map(([field, type, text]) => `${about(text, "    ")}    var ${safe(field)}: ${type}\n`);
  return `${about(it.description)}nonisolated struct ${name}: Codable, Hashable, Sendable {\n${fields.join("")}}\n`;
});
files["ios/Raff/Made/Models.swift"] = `// ${note}\n\nimport Foundation\n\n${models.join("\n")}`;

// ---- The version, the same as of the server

const version = read("server/Cargo.toml").match(/^version = "(.+)"$/m)![1];
const project = read("ios/project.yml");
files["ios/project.yml"] = project.replace(/(MARKETING_VERSION: ").+"/, `$1${version}"`);

// ---- Words

const swift = (text: string) =>
  text
    .replaceAll(/%(\d)\$[^a-z]*([a-z])/g, (_, at, kind) => `%${at}$${kind === "d" ? "lld" : "@"}`)
    .replaceAll("%s", "%@")
    .replaceAll("%d", "%lld")
    .replaceAll("\\'", "'")
    // iOS writes these in another way than Android, and shows what it does not know as it is.
    .replaceAll(/\\u([0-9a-fA-F]{4})/g, (_, code) => String.fromCharCode(parseInt(code, 16)))
    .replaceAll("&amp;", "&")
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">");
const quoted = (text: string) => swift(text).replaceAll(/(?<!\\)"/g, '\\"').replaceAll("\n", " ");
const xml = (text: string) =>
  swift(text).replaceAll('\\"', '"').replaceAll("\\n", "\n").replaceAll("&", "&amp;").replaceAll("<", "&lt;");

for (const language of ["en", "de", "es", "fr", "tr", "ar"]) {
  const strings = [];
  const plurals = [];
  const names = new Set<string>();
  const name = (key: string) => {
    if (names.has(key)) throw new Error(`Android and the iPhone both have a word "${key}", and one would replace the other`);
    names.add(key);
    known.add(key);
  };
  for (const folder of ["android/app/src/main/res", "ios/words"]) {
    const file = read(`${folder}/values${language === "en" ? "" : `-${language}`}/strings.xml`);
    for (const [, key, , text] of file.matchAll(/<string name="(\w+)"([^>]*)>(.*?)<\/string>/gs)) {
      name(key!);
      strings.push(`"${key}" = "${quoted(text!)}";`);
    }
    for (const [, key, items] of file.matchAll(/<plurals name="(\w+)">(.*?)<\/plurals>/gs)) {
      name(key!);
      const each = [...items!.matchAll(/<item quantity="(\w+)">(.*?)<\/item>/gs)];
      // Which of the numbers decides? The one that is written as a number.
      const at = Number(each.map(([, , text]) => text!.match(/%(\d)\$[^a-z]*d/)?.[1]).find(Boolean) ?? 1);
      const lines = each.map(([, kind, text]) => `<key>${kind}</key><string>${xml(text!)}</string>`);
      plurals.push(
        `<key>${key}</key><dict><key>NSStringLocalizedFormatKey</key><string>%${at}$#@n@</string><key>n</key><dict>` +
          "<key>NSStringFormatSpecTypeKey</key><string>NSStringPluralRuleType</string>" +
          `<key>NSStringFormatValueTypeKey</key><string>lld</string>${lines.join("")}</dict></dict>`,
      );
    }
  }
  const folder = `ios/Raff/Made/${language}.lproj`;
  // What iOS says when it asks for the camera and so on, it reads from a file of its own.
  const asked = strings.filter((line) => line.startsWith('"NS'));
  files[`${folder}/InfoPlist.strings`] = `/* ${note} */\n${asked.join("\n")}\n`;
  files[`${folder}/Localizable.strings`] = `/* ${note} */\n${strings.filter((line) => !asked.includes(line)).join("\n")}\n`;
  files[`${folder}/Localizable.stringsdict`] =
    '<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" ' +
    `"http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n<!-- ${note} -->\n<plist version="1.0"><dict>\n${plurals.join("\n")}\n</dict></plist>\n`;
}

// A word that is written wrong would only show on a screen that nobody looks at.
for (const path of new Glob("{Raff,Share,FilesApp,Message}/**/*.swift").scanSync(import.meta.dir)) {
  for (const [, key] of read(`ios/${path}`).matchAll(/\bt\(\s*"(\w+)"/g))
    if (!known.has(key!)) throw new Error(`${path}: there is no word "${key}"`);
}

for (const [path, text] of Object.entries(files)) {
  if (process.argv.includes("--check")) {
    if (read(path) !== text) throw new Error(`Run "bun made.ts" in ios: ${path}`);
    continue;
  }
  mkdirSync(`${root}/${path}`.replace(/\/[^/]*$/, ""), { recursive: true });
  writeFileSync(`${root}/${path}`, text);
}
console.log(`${Object.keys(files).length} files`);
