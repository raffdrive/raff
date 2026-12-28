import type * as Texts from "#lib/paraglide/messages/_index.js";

/** All texts in the language of this page. They are here before the first screen is. */
export const m = {} as typeof Texts;

/** Which one it is says first.js. Every language is a file of its own, so nobody loads the others. */
export async function loadTexts(language: string) {
  const { version } = document.documentElement.dataset;
  Object.assign(m, await import(/* @vite-ignore */ `/words/${language}.js?v=${version}`));
}

/**
 * Several things on one line, without those that are not there. In a language from right to left each
 * stays whole. Otherwise an English name next to a date gets mixed up with it.
 */
export function line(parts: unknown[], between: " · " | ", " = " · ") {
  const there = parts.filter(Boolean).map(String);
  if (document.documentElement.dir !== "rtl") return there.join(between);
  return there.map((part) => `\u2068${part}\u2069`).join(between.replace(",", "،"));
}
