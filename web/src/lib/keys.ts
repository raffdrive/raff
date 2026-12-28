import { m } from "#lib/paraglide/messages.js";

/** What somebody can do with the keyboard. The first way is the one that menus and help show. */
const all = {
  search: ["/"],
  help: ["?", "؟"],
  newFolder: ["Shift+F"],
  upload: ["Shift+U"],
  open: ["Enter"],
  pick: ["Space"],
  all: ["Ctrl+A"],
  close: ["Escape"],
  details: ["Shift+I", "Alt+Enter"],
  rename: ["F2"],
  star: ["Shift+S"],
  tags: ["Shift+T"],
  move: ["Shift+M"],
  copy: ["Ctrl+C"],
  cut: ["Ctrl+X"],
  paste: ["Ctrl+V"],
  remove: ["Delete"],
};
export type Shortcut = keyof typeof all;

const isMac = /mac|iphone|ipad/i.test(navigator.platform);

/** What was pressed, such as "Ctrl+C". Letters go by their place, so they also work in Arabic. */
function pressed({ key, code, shiftKey, altKey, ctrlKey, metaKey }: KeyboardEvent) {
  const isLetter = code.startsWith("Key");
  const held = [
    (isMac ? metaKey : ctrlKey) && "Ctrl",
    altKey && "Alt",
    // A sign like "?" needs Shift on one keyboard and not on another.
    shiftKey && (isLetter || key.length > 1) && "Shift",
  ];
  return [...held, isLetter ? code.slice(3) : key === " " ? "Space" : key]
    .filter(Boolean)
    .join("+");
}

export function shortcutOf(event: KeyboardEvent): Shortcut | undefined {
  const now = pressed(event);
  return (Object.keys(all) as Shortcut[]).find((one) => all[one].includes(now));
}

/** Somebody types, or something lies on top of the page. Then a letter is only a letter. */
export const isBusy = ({ target }: Event) =>
  (target as Element).matches("input:not([type=checkbox]), textarea, select") ||
  !!document.querySelector("dialog[open]");

const names: Record<string, string> = {
  Ctrl: isMac ? "⌘" : "Ctrl",
  Alt: isMac ? "⌥" : "Alt",
  Escape: "Esc",
};
/** As it stands on the keys. */
export const keysOf = (what: Shortcut) => all[what][0]!.split("+").map((key) => names[key] ?? key);

/** For the window with all of them. */
export const groups = () => [
  {
    title: m.shortcuts_everywhere(),
    lines: [
      { keys: keysOf("search"), text: m.search() },
      { keys: keysOf("newFolder"), text: m.new_folder() },
      { keys: keysOf("upload"), text: m.upload_files() },
      { keys: keysOf("help"), text: m.key_help() },
    ],
  },
  {
    title: m.shortcuts_choose(),
    lines: [
      { keys: ["↑", "↓"], text: m.key_arrows() },
      { keys: ["Shift", "↓"], text: m.key_more() },
      { keys: ["A…Z"], text: m.key_letters() },
      { keys: keysOf("open"), text: m.key_open() },
      { keys: keysOf("pick"), text: m.key_pick() },
      { keys: keysOf("all"), text: m.key_all() },
      { keys: keysOf("close"), text: m.key_close() },
    ],
  },
  {
    title: m.shortcuts_selected(),
    lines: [
      { keys: keysOf("details"), text: m.details() },
      { keys: keysOf("rename"), text: m.rename() },
      { keys: keysOf("copy"), text: m.copy() },
      { keys: keysOf("cut"), text: m.cut() },
      { keys: keysOf("paste"), text: m.paste() },
      { keys: keysOf("move"), text: m.move() },
      { keys: keysOf("star"), text: m.key_star() },
      { keys: keysOf("tags"), text: m.tags() },
      { keys: keysOf("remove"), text: m.remove_file() },
    ],
  },
];
