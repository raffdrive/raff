import { MediaQuery } from "svelte/reactivity";
import type { Sort } from "#lib/files/folder.ts";

// What a person chose on this device. It stays on the device and is never sent.
const start = {
  sideBar: "slim" as "slim" | "wide",
  colours: "auto" as "auto" | "light" | "dark",
  /** One of those in themes.ts. */
  theme: "blue" as "blue" | "green" | "purple" | "brown" | "grey",
  /** Nothing: the first one of the browser that Raff has. See first.js. */
  language: "",
  view: "list" as "list" | "tiles",
  sort: "name" as Sort,
  down: false,
  /** Quick access on the start page is not folded away. */
  quick: true,
  /** The list of news still asks whether they want messages on this device. */
  offerPush: true,
};

function load(): typeof start {
  try {
    return { ...start, ...JSON.parse(localStorage.getItem("choices") ?? "{}") };
  } catch {
    return { ...start };
  }
}

export const choices = $state(load());

/** What a phone paints around the page. */
function paintAround() {
  const bar = getComputedStyle(document.documentElement).getPropertyValue("--color-bar").trim();
  for (const one of document.querySelectorAll("meta[name=theme-color]"))
    one.setAttribute("content", bar);
  localStorage.setItem("bar", bar); // for the first moment of the next time, see first.js
}
const dark = new MediaQuery("(prefers-color-scheme: dark)");

/** Call once, in the outermost layout. */
export function keepChoices() {
  $effect.pre(() => {
    Object.assign(document.documentElement.dataset, choices);
    localStorage.setItem("choices", JSON.stringify(choices));
    void dark.current;
    paintAround();
  });
}
