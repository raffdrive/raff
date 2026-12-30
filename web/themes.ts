// Makes the other themes out of the blue one in src/app.css: the same lightness, turned to another
// hue. The app gets the same ones. So a colour is only ever chosen once. After you change one there: `bun themes.ts`.
import { readFileSync, writeFileSync } from "node:fs";

type Lch = [light: number, chroma: number, hue: number];

/** How far each one is from grey, compared to blue, and its hue. */
const themes = {
  green: { strength: 0.72, hue: 158, second: "blue" },
  purple: { strength: 0.95, hue: 303 },
  brown: { strength: 0.5, hue: 52 },
  grey: { strength: 0.08, hue: 262 },
};
/** Everything else, such as gold, red and the kinds of files, is the same in every theme. */
const turned =
  "paper panel ink mute line field bar bar-ink bar-on bar-on-ink button soft soft-ink selected accent track".split(
    " ",
  );
/** What can be read or seen on what, and how clearly it has to stand out. */
const pairs: [on: string, what: string, least: number][] = [
  ...["paper", "panel", "soft", "selected"].flatMap((on) => [
    [on, "ink", 7] as [string, string, number],
    [on, "accent", 4.5] as [string, string, number],
  ]),
  ...["paper", "panel"].flatMap((on) =>
    ["mute", "second", "number"].map((what) => [on, what, 4.5] as [string, string, number]),
  ),
  ["paper", "field", 3],
  ["bar", "bar-ink", 4.5],
  ["bar-on", "bar-on-ink", 4.5],
  ["soft", "soft-ink", 4.5],
  ["button", "button-ink", 4.5],
];
/** The same in the app, where every text lies on the night: only the dark ones. */
const inNight = ["ink", "mute", "accent", "second", "number"];

const css = readFileSync("src/app.css", "utf8");
/** [light, dark] */
const blue = Object.fromEntries(
  [...css.matchAll(/--color-([\w-]+): (?:light-dark\((#\w+), (#\w+)\)|(#\w+));/g)].map(
    ([, name, light, dark, both]) => [name, [light ?? both, dark ?? both]],
  ),
) as Record<string, [string, string]>;

const linear = (hex: string) =>
  [1, 3, 5].map((at) => {
    const it = Number.parseInt(hex.slice(at, at + 2), 16) / 255;
    return it <= 0.04045 ? it / 12.92 : ((it + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];

// https://bottosson.github.io/posts/oklab/
function toLch(hex: string): Lch {
  const [r, g, b] = linear(hex);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const x = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const y = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  const light = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  return [light, Math.hypot(x, y), (Math.atan2(y, x) * 180) / Math.PI];
}

function toRgb([light, chroma, hue]: Lch) {
  const [x, y] = [Math.cos, Math.sin].map((of) => chroma * of((hue * Math.PI) / 180)) as [
    number,
    number,
  ];
  const l = (light + 0.3963377774 * x + 0.2158037573 * y) ** 3;
  const m = (light - 0.1055613458 * x - 0.0638541728 * y) ** 3;
  const s = (light - 0.0894841775 * x - 1.291485548 * y) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
}

/** The nearest one that a screen can show. */
function toHex(lch: Lch): string {
  const rgb = toRgb(lch);
  if (rgb.some((it) => it < -0.0005 || it > 1.0005)) return toHex([lch[0], lch[1] - 0.002, lch[2]]);
  const code = rgb.map((it) => {
    const kept = Math.min(Math.max(it, 0), 1);
    const value = kept <= 0.0031308 ? kept * 12.92 : 1.055 * kept ** (1 / 2.4) - 0.055;
    return Math.round(value * 255)
      .toString(16)
      .padStart(2, "0");
  });
  return `#${code.join("")}`;
}

const brightness = (hex: string) => {
  const [r, g, b] = linear(hex);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
function contrast(one: string, other: string) {
  const [low, high] = [brightness(one), brightness(other)].toSorted((a, b) => a - b) as [
    number,
    number,
  ];
  return (high + 0.05) / (low + 0.05);
}

function turn(hex: string, { strength, hue }: { strength: number; hue: number }, lighter = 0) {
  const [light, chroma] = toLch(hex);
  return toHex([light + lighter, chroma * strength, hue]);
}

const made = Object.entries(themes).map(([name, theme]) => {
  const colours = Object.fromEntries(
    Object.entries(blue).map(([key, both]) => [
      key,
      turned.includes(key) ? both.map((hex) => turn(hex, theme)) : both,
    ]),
  ) as Record<string, [string, string]>;
  // The green tile between green ones would say nothing.
  if ("second" in theme) colours.second = ["#1c4e9c", "#5b93e6"];
  for (const [on, what, least] of pairs) {
    for (const mode of [0, 1] as const) {
      const isOnDark = brightness(colours[on]![mode]) < 0.18;
      // A button is changed itself, because its words are always white.
      const [key, way] = what === "button-ink" ? ["button", -1] : [what, isOnDark ? 1 : -1];
      let by = 0;
      while (contrast(colours[on]![mode], colours[what]![mode]) < least) {
        by += 0.005 * way!;
        if (Math.abs(by) > 0.3) throw new Error(`${name}: ${what} cannot be read on ${on}`);
        colours[key!]![mode] = turn(blue[key!]![mode], theme, by);
      }
    }
  }
  return { name, colours, keys: "second" in theme ? [...turned, "second"] : turned };
});

for (const { name, colours } of [{ name: "blue", colours: blue }, ...made]) {
  for (const what of inNight) {
    if (contrast(colours.night![1], colours[what]![1]) < 4.5)
      throw new Error(`${name}: ${what} cannot be read in the app`);
  }
}

const note = "Made by web/themes.ts from the blue theme. Change nothing here.";
/** Blue is written down too, so a swatch can show it while another one is on. */
const sheet = [{ name: "blue", colours: blue, keys: ["button"] }, ...made].map((it) => {
  const { name, colours, keys } = it;
  const lines = keys.map((key) => `    --color-${key}: light-dark(${colours[key]!.join(", ")});`);
  return `  [data-theme="${name}"] {\n${lines.join("\n")}\n  }`;
});

/** The app has no colours of its own either. */
const inApp =
  "paper panel ink mute line field bar bar-ink bar-on bar-on-ink button soft soft-ink selected accent second number track danger pdf doc sheet picture video zip".split(
    " ",
  );
const inKotlin = [{ name: "blue", colours: blue }, ...made].map(({ name, colours }) => {
  const [light, dark] = [0, 1].map((mode) => {
    const all = inApp.map((key) => {
      const kotlin = key.replaceAll(/-(\w)/g, (_, letter: string) => letter.toUpperCase());
      return `            ${kotlin} = Color(0xff${colours[key]![mode as 0 | 1].slice(1)})`;
    });
    return `        Colours(\n            isDark = ${!!mode},\n${all.join(",\n")}\n        )`;
  });
  return `    ${name[0]!.toUpperCase()}${name.slice(1)}(\n${light},\n${dark}\n    )`;
});
const kotlin = `package app.raffdrive.ui

import androidx.compose.ui.graphics.Color

/** ${note} */
enum class Hue(val light: Colours, val dark: Colours) {
${inKotlin.join(",\n")}
}
`;

const inSwift = [{ name: "blue", colours: blue }, ...made].map(({ name, colours }) => {
  const all = inApp.map((key) => {
    const swift = key.replaceAll(/-(\w)/g, (_, letter: string) => letter.toUpperCase());
    return `        ${swift}: Color(${colours[key]!.map((hex) => `0x${hex.slice(1)}`).join(", ")})`;
  });
  return `    static let ${name} = Colours(\n${all.join(",\n")}\n    )`;
});
const swift = `import SwiftUI

/// ${note}
extension Colours {
${inSwift.join("\n\n")}
}
`;

const files = {
  "../ios/Raff/Made/Hue.swift": swift,
  "src/themes.css": `/* ${note} */\n@layer components {\n${sheet.join("\n")}\n}\n`,
  "../android/app/src/main/kotlin/app/raffdrive/ui/Hue.kt": kotlin,
};

for (const [path, text] of Object.entries(files)) {
  if (!process.argv.includes("--check")) writeFileSync(path, text);
  else if (readFileSync(path, "utf8") !== text) throw new Error(`Run "bun themes.ts": ${path}`);
}
