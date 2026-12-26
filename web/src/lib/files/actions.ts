import {
  addFolder,
  type Found,
  type Item,
  moveItem,
  star,
  takeBack,
  toTrash,
  unstar,
} from "#lib/api/index.ts";
import { tell } from "#lib/notices.svelte.ts";
import { m } from "#lib/paraglide/messages.js";
import { patch } from "./folder.ts";
import { askListsAgain, askNow } from "./live.svelte.ts";

/** What a list knows about an item. Outside of its folder it also says where it is. */
export type Line = Item & Partial<Found>;

/** The folder that is open, if it is one and not a search. */
export type At = string | undefined;

/** The folder that a line is in, as far as this person can see it. */
const homeOf = (item: Line, at: At) => item.folder?.id ?? at;

/** The line as it will be, for {@link patch}. */
const inFolder = (item: Line, id: At, name = item.folder?.name ?? ""): Found =>
  ({ ...item, folder: id ? { id, name } : null }) as Found;

/** So many requests at the same time. More would only wait in the browser. */
const TOGETHER = 6;

/** Does this for all of them. What did not work comes back, with the reason. */
async function each<T>(all: T[], run: (one: T) => Promise<unknown>) {
  const waiting = [...all];
  const failed: { one: T; error: Error }[] = [];
  const work = async () => {
    for (let one = waiting.shift(); one !== undefined; one = waiting.shift()) {
      try {
        await run(one);
      } catch (error) {
        failed.push({ one, error: error as Error });
      }
    }
  };
  await Promise.all(Array.from({ length: Math.min(TOGETHER, all.length) }, work));
  return failed;
}

/**
 * Shows a change at once and then tells the server. What the server refuses goes back to how it was.
 * `now` are the lines as they will be. What is missing there goes away.
 */
async function change(
  items: Line[],
  at: At,
  now: Found[],
  send: (item: Line) => Promise<unknown>,
): Promise<Line[]> {
  patch(
    items.map(({ id }) => id),
    now,
  );
  const failed = await each(items, send);
  if (failed.length) {
    const back = failed.map(({ one }) => inFolder(one, homeOf(one, at)));
    patch(
      back.map(({ id }) => id),
      back,
    );
    tell({ error: failed[0]!.error });
  }
  askListsAgain();
  await askNow();
  return items.filter((item) => !failed.some(({ one }) => one === item));
}

export function rename(item: Line, name: string, at: At) {
  const now = [inFolder({ ...item, name }, homeOf(item, at))];
  return change([item], at, now, ({ id }) => moveItem(id, { name }));
}

export async function move(items: Line[], to: { id: string; name: string }, at: At) {
  const moving = items.filter((item) => item.id !== to.id && homeOf(item, at) !== to.id);
  const now = moving.map((item) => inFolder(item, to.id, to.name));
  const done = await change(moving, at, now, ({ id }) => moveItem(id, { folder: to.id }));
  if (!done.length) return;
  const back = () => {
    const home = done.map((item) => inFolder(item, homeOf(item, at)));
    void change(now, to.id, home, ({ id }) => {
      const folder = home.find((item) => item.id === id)?.folder;
      return moveItem(id, { folder: folder?.id });
    });
  };
  tell({
    text: m.moved({ count: done.length, name: done[0]!.name, folder: to.name }),
    action: done.every((item) => homeOf(item, at)) ? { text: m.undo(), run: back } : undefined,
  });
}

export async function remove(items: Line[], at: At) {
  const done = await change(items, at, [], ({ id }) => toTrash(id));
  if (!done.length) return;
  const back = () => {
    const home = done.map((item) => inFolder(item, homeOf(item, at)));
    void change(done, at, home, ({ id }) => takeBack(id));
  };
  tell({
    text: m.removed({ count: done.length, name: done[0]!.name }),
    action: { text: m.undo(), run: back },
  });
}

export function setStar(items: Line[], isStarred: boolean, at: At) {
  const now = items.map((item) => inFolder({ ...item, isStarred }, homeOf(item, at)));
  return change(items, at, now, ({ id }) => (isStarred ? star(id) : unstar(id)));
}

/** Its ID, or an error with the reason. */
export async function makeFolder(name: string, at: string) {
  const { id } = await addFolder(at, { name });
  await askNow();
  return id;
}

/** The browser saves it like any other download. */
export function download(items: Line[], source: Source) {
  const [first] = items;
  if (!first) return;
  if (items.length === 1 && !first.isFolder) {
    const link = Object.assign(document.createElement("a"), {
      href: source.file(first.id),
      download: first.name,
    });
    link.click();
    return;
  }
  // A form can carry thousands of IDs, and the answer never has to fit into the memory of the page.
  const form = document.createElement("form");
  Object.assign(form, { method: "post", action: source.zip, hidden: true });
  for (const { id } of items) {
    form.append(Object.assign(document.createElement("input"), { name: "item", value: id }));
  }
  document.body.append(form);
  form.submit();
  form.remove();
}

/** Where the bytes come from: from the files of a person, or through a public link. */
export interface Source {
  file: (id: string) => string;
  zip: string;
}
export const mine: Source = { file: (id) => `/api/files/${id}/content`, zip: "/api/zip" };
