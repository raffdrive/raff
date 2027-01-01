import { SvelteSet } from "svelte/reactivity";
import {
  _delete,
  addFolder,
  type Copied,
  copyItem,
  type Found,
  type FoundInside,
  getLink,
  type Item,
  moveItem,
  star,
  tagItem,
  takeBack,
  toTrash,
  type Trash,
  type TrashItem,
  unstar,
  unpack as unpackZip,
  untagItem,
} from "#lib/api/index.ts";
import { goto } from "$app/navigation";
import { page } from "$app/state";
import { client } from "#lib/client.ts";
import { tell, tellWhile } from "#lib/notices.svelte.ts";
import { m } from "#lib/texts.ts";
import { patch } from "./folder.ts";
import { askListsAgain, askNow } from "./live.svelte.ts";

/** What a list knows about an item. Outside of its folder it also says where it is. */
export type Line = Item &
  Partial<Found> &
  Partial<Pick<FoundInside, "text" | "page">> &
  Partial<Pick<TrashItem, "trashedAt" | "trashedBy">>;

/** The folder that is open, if it is one and not a search. */
export type At = string | undefined;

/** The folder that a line is in, as far as this person can see it. */
const homeOf = (item: Line, at: At) => item.folder?.id ?? at;

/** The line as it will be, for {@link patch}. Only the page about the space knows how big folders are. */
const inFolder = (item: Line, id: At, name = item.folder?.name ?? ""): Found =>
  ({
    ...item,
    bytes: item.isFolder ? 0 : item.bytes,
    folder: id ? { id, name } : null,
  }) as Found;

/** A folder with very much in it takes a while. The server gives up after as long. */
const LONG = { patience: 600_000 };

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

interface Change {
  items: Line[];
  at: At;
  /** The lines as they will be. What is missing here goes away. */
  now: Found[];
  /** The lines as they are, for those that the server refuses. */
  before?: Found[];
  send: (item: Line) => Promise<unknown>;
}

/** Shows a change at once and then tells the server. What it refuses goes back to how it was. */
async function show({ items, at, now, before, send }: Change) {
  patch(
    items.map(({ id }) => id),
    now,
  );
  const failed = await each(items, send);
  if (failed.length) {
    const ids = failed.map(({ one }) => one.id);
    const back = before ?? items.map((item) => inFolder(item, homeOf(item, at)));
    patch(
      ids,
      back.filter(({ id }) => ids.includes(id)),
    );
  }
  void askListsAgain(true);
  await askNow();
  const done = items.filter((item) => !failed.some(({ one }) => one === item));
  return { done, error: failed[0]?.error };
}

/** The same, and tells if something went wrong. These worked. */
async function change(it: Change): Promise<Line[]> {
  const { done, error } = await show(it);
  if (error) tell({ error });
  return done;
}

/** Nothing, or why it did not work. */
export async function rename(item: Line, name: string, at: At) {
  const now = [inFolder({ ...item, name }, homeOf(item, at))];
  const send = ({ id }: Line) => moveItem(id, { name });
  return (await show({ items: [item], at, now, send })).error;
}

export async function move(items: Line[], to: { id: string; name: string }, at: At) {
  const moving = items.filter((item) => item.id !== to.id && homeOf(item, at) !== to.id);
  const now = moving.map((item) => inFolder(item, to.id, to.name));
  const send = ({ id }: Line) => moveItem(id, { folder: to.id }, LONG);
  const done = await change({ items: moving, at, now, send });
  if (!done.length) return;
  const back = () => {
    const home = done.map((item) => inFolder(item, homeOf(item, at)));
    const sendBack = ({ id }: Line) => {
      const folder = home.find((item) => item.id === id)?.folder;
      return moveItem(id, { folder: folder?.id }, LONG);
    };
    void change({ items: now, at: to.id, now: home, send: sendBack });
  };
  tell({
    text: m.moved({ count: done.length, name: done[0]!.name, folder: to.name }),
    action: done.every((item) => homeOf(item, at)) ? { text: m.undo(), run: back } : undefined,
  });
}

/** Only the server knows the new names, so the copies show when they are there. */
export async function copy(items: Line[], to: { id: string; name: string }) {
  const [first] = items;
  if (!first) return;
  const about = { count: items.length, name: first.name, folder: to.name };
  const copies: Copied[] = [];
  const stop = tellWhile(() =>
    items.length > 1
      ? {
          text: m.copying_some({ ...about, done: copies.length }),
          part: copies.length / items.length,
        }
      : { text: m.copying_to({ name: first.name, folder: to.name }) },
  );
  const failed = await each(items, async ({ id }) => {
    copies.push(await copyItem(id, { folder: to.id }, LONG));
  });
  stop();
  void askListsAgain(true);
  await askNow();
  const error = failed[0]?.error;
  if (!copies.length) return tell({ error });
  const back = async () => {
    const lost = await each(copies, ({ id }) => toTrash(id));
    if (lost[0]) tell({ error: lost[0].error });
    await askNow();
  };
  tell({
    error,
    text: error
      ? m.copied_some({ done: copies.length, count: items.length, folder: to.name })
      : m.copied_to({ ...about, name: copies[0]!.name }),
    action: { text: m.undo(), run: () => void back() },
  });
}

/** The zips that are unpacked right now. */
export const unpacking = new SvelteSet<string>();
/** A new folder beside the zip. It fills while they wait, or do something else. */
export async function unpack({ id, name }: Line) {
  if (unpacking.has(id)) return;
  unpacking.add(id);
  const stop = tellWhile(() => ({ text: m.unpacking({ name }) }));
  const done = await unpackZip(id, LONG).catch((error: Error) => error);
  stop();
  unpacking.delete(id);
  await askNow();
  if (done instanceof Error) return tell({ error: done });
  const { id: folder, failed, problems, stopped } = done;
  const why = stopped ?? (problems[0] && `${problems[0].path}: ${problems[0].why}`);
  tell({
    text: failed || stopped ? m.unpacked_some({ name: done.name }) : m.unpacked(done),
    error: why ? new Error(why) : undefined,
    action: folder ? { text: m.open(), run: () => void goto(`/folder/${folder}`) } : undefined,
  });
}

export async function remove(items: Line[], at: At) {
  const done = await change({ items, at, now: [], send: ({ id }) => toTrash(id) });
  if (!done.length) return;
  const back = () => {
    const now = done.map((item) => inFolder(item, homeOf(item, at)));
    void change({ items: done, at, now, before: [], send: ({ id }) => takeBack(id) });
  };
  tell({
    text: m.removed({ count: done.length, name: done[0]!.name }),
    action: { text: m.undo(), run: back },
  });
}

/** Out of the bins at once. If the server says no to one, they are asked again. */
async function leaveTrash<T>(items: Line[], send: (id: string) => Promise<T>) {
  const ids = new Set(items.map(({ id }) => id));
  client.setQueriesData<Trash>(
    { queryKey: ["trash"] },
    (bin) => bin && { ...bin, items: bin.items.filter(({ id }) => !ids.has(id)) },
  );
  const answers: T[] = [];
  const failed = await each(items, async ({ id }) => {
    answers.push(await send(id));
  });
  if (failed.length) void client.invalidateQueries({ queryKey: ["trash"] });
  return { answers, failed };
}

export async function restore(items: Line[]) {
  const { answers, failed } = await leaveTrash(items, takeBack);
  if (failed[0]) tell({ error: failed[0].error });
  else tell({ text: m.restored({ count: answers.length, name: answers[0]!.name }) });
  void askNow();
}

/** Those that did not work, and why. */
export async function deleteForever(items: Line[]) {
  const { failed } = await leaveTrash(items, (id) => _delete(id));
  void askListsAgain(true);
  return failed;
}

export function setStar(items: Line[], isStarred: boolean, at: At) {
  const now = items.map((item) => inFolder({ ...item, isStarred }, homeOf(item, at)));
  return change({ items, at, now, send: ({ id }) => (isStarred ? star(id) : unstar(id)) });
}

/** `now` are the same lines, with or without this tag. */
export function setTag(items: Line[], now: Line[], tag: string, isOn: boolean, at: At) {
  const send = ({ id }: Line) => (isOn ? tagItem(tag, id) : untagItem(tag, id));
  return change({ items, at, now: now.map((item) => inFolder(item, homeOf(item, at))), send });
}

/** Without https the browser has no clipboard. Then `show` shows the link instead. */
export async function copyLink({ id }: Line, showIt: () => void) {
  try {
    // Safari only copies what begins while the finger is still there, so it gets a promise.
    const text = getLink(id).then((link) => new Blob([link!.address], { type: "text/plain" }));
    await navigator.clipboard.write([new ClipboardItem({ "text/plain": text })]);
    tell({ text: m.link_copied() });
  } catch {
    showIt();
  }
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
      // The numbers in a zip only mean something for this version of it.
      href: source.file(first.id, source.isInside ? first.version : undefined),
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
  /** With its version, the browser never shows the picture that was there before. */
  file: (id: string, version?: string | null) => string;
  /** A film or a song, converted, from this second on. Nothing in a zip can be played. */
  film?: (id: string, version: string | null | undefined, from: number, all: boolean) => string;
  /** Moments of a film, all in one picture. */
  scenes?: (id: string, version: string) => string;
  /** A letter or slides, as a PDF. */
  pdf?: (id: string, version: string) => string;
  /** One sheet of a table. */
  table?: (id: string, version: string, sheet: number) => string;
  /** What is in it. The same address always has the same picture, so the browser keeps it. */
  picture: (item: Line, isLarge?: boolean) => string;
  zip: string;
  /** What all of these addresses begin with. */
  at: string;
  /** Of a zip. Much of what is in it only opens after it is unpacked. */
  isInside: boolean;
  /** Whether a new file waits for the virus scanner. */
  scansFiles: boolean;
}
/** For what is in a zip with the version of the zip, or an empty one until we know it. */
export const sourceAt = (at: string, zip?: string): Source => {
  const isInside = zip !== undefined;
  return {
    at,
    isInside,
    get scansFiles() {
      return !!page.data.scansFiles;
    },
    file: (id, version) => `${at}/files/${id}/content` + (version ? `?version=${version}` : ""),
    film: isInside
      ? undefined
      : (id, version, from, all) =>
          `${at}/files/${id}/film?from=${from}&convert=${all}` +
          (version ? `&version=${version}` : ""),
    scenes: isInside ? undefined : (id, version) => `${at}/files/${id}/scenes?version=${version}`,
    pdf: isInside ? undefined : (id, version) => `${at}/files/${id}/pdf?version=${version}`,
    table: isInside
      ? undefined
      : (id, version, sheet) => `${at}/files/${id}/table?version=${version}&sheet=${sheet}`,
    picture: ({ id, version }, isLarge = false) =>
      `${at}/files/${id}/picture?version=${version}&large=${isLarge}`,
    zip: `${at}/zip` + (zip ? `?version=${zip}` : ""),
  };
};
export const mine = sourceAt("/api");

/** In a header, because addresses are written into logs. */
export const withPassword = (password?: string): Record<string, string> =>
  password === undefined ? {} : { "Raff-Password": encodeURIComponent(password) };
