import {
  experimental_streamedQuery as streamedQuery,
  type FetchQueryOptions,
  type InfiniteData,
  type QueryState,
} from "@tanstack/svelte-query";
import {
  type Above,
  type Drive,
  type Folder,
  type Found,
  getSearchInsideQueryKey,
  getSearchSimilarQueryKey,
  type Inside,
  type Item,
  type Listing,
  openFolder,
  show,
  type StorageParts,
  type Trash,
  visitFolder,
} from "#lib/api/index.ts";
import { page } from "$app/state";
import { client } from "#lib/client.ts";
import { m } from "#lib/texts.ts";
import { beginAt } from "./live.svelte.ts";

/** The first screen comes alone, so it is there quickly. first.js asks for exactly the same. */
const FIRST = 200;
const MORE = 1000;

/** A folder. What a visitor gets says nothing about the folder itself. */
type Known = Listing & Partial<Pick<Folder, "itself">>;
/** `gone` are lines that an earlier part still had. */
type Part = { items: { id: string }[]; next?: string | null; gone?: string[] };
type Which = { after?: string; most: number };

/** Something in this part can be here already, because it was changed a moment ago. */
export function join<T extends Part>(known: T, part: T): T {
  if (!known.items.length) return part;
  const ids = new Set([...part.items.map(({ id }) => id), ...(part.gone ?? [])]);
  return { ...part, items: [...known.items.filter(({ id }) => !ids.has(id)), ...part.items] };
}

/** What changed while a folder was still on its way. Its parts can be older than that. */
const late = new Set<Map<string, Found | undefined>>();

/** A long list, part for part. While `next` is there, more is on its way. */
const inParts = <T extends Part>(
  ask: (which: Which, options: { signal: AbortSignal }) => Promise<T>,
  folder?: string,
) => ({
  queryFn: streamedQuery({
    async *streamFn({ signal }) {
      const news = new Map<string, Found | undefined>();
      late.add(news);
      try {
        let part: T | undefined;
        do {
          const after = part?.next ?? undefined;
          part = await ask({ after, most: after ? MORE : FIRST }, { signal });
          yield part;
        } while (part.next);
        const here = [...news.values()].filter((item) => item?.folder?.id === folder);
        if (folder && news.size) yield { ...part, items: here, gone: [...news.keys()] };
      } finally {
        late.delete(news);
      }
    },
    reducer: join<T>,
    initialValue: { items: [] as T["items"] } as T,
    refetchMode: "replace",
  }),
  // Comparing 10,000 files with the last answer costs more than drawing the few on the screen.
  structuralSharing: false as const,
});

async function openAndFollow(id: string, ...rest: [Which, RequestInit]): Promise<Known> {
  const folder = await openFolder(id, ...rest);
  beginAt(folder.changes);
  return folder;
}

/**
 * Changes come by themselves, see live.svelte.ts. So a folder that we know stays good for a while.
 * With the ID of a public link it is what a visitor sees.
 */
export const folderOf = (id: string, link?: string) =>
  ({
    queryKey: ["folder", id, link] as readonly unknown[],
    ...inParts<Known>(
      (...which) => (link ? visitFolder(link, id, ...which) : openAndFollow(id, ...which)),
      id,
    ),
    staleTime: 60_000,
  }) satisfies FetchQueryOptions<Known>;

/** The recycle bin of a drive. */
export const trashOf = (drive: string) =>
  ({
    queryKey: ["trash", drive] as readonly unknown[],
    ...inParts<Trash>((...which) => show(drive, ...which)),
  }) satisfies FetchQueryOptions<Trash>;

/**
 * What the virus scanner says comes a moment after the file. Nobody tells a visitor what changed, so
 * they look again.
 */
export const again = (query: { state: { data?: unknown } }) => {
  const known = query.state.data as Listing | undefined;
  const waits = known?.items.some(({ isFolder, scan }) => !isFolder && !scan);
  return page.data.scansFiles && waits ? 5000 : false;
};

const folders = () => client.getQueryCache().findAll({ queryKey: ["folder"] });
const listing = ({ state }: { state: QueryState }) => state.data as Known | undefined;

/** Lists of files that are no folder. Which lines belong to them, only the server knows. */
export const isList = ([key]: readonly unknown[]) =>
  typeof key === "string" &&
  /^\/api\/(shared|starred|recent|links|search|tags\/.*\/items)$/.test(key);

/** What takes the space in a drive. */
export const isStorage = ([key]: readonly unknown[]) =>
  /^\/api\/drives\/.*\/storage$/.test(String(key));

/** Files with the words of a search in their text, or about the same. */
const INSIDE = [...getSearchInsideQueryKey(), ...getSearchSimilarQueryKey()];

/** Something changed. Every folder that we know gets these lines as they are now, and no others. */
export function patch(changed: Iterable<string>, items: Found[]) {
  const ids = new Set(changed);
  const now = new Map(items.map((item) => [item.id, item]));
  for (const news of late) for (const id of ids) news.set(id, now.get(id));
  const fresh = <T extends Found>(lines: T[]) =>
    lines
      .filter(({ id }) => !ids.has(id) || now.has(id))
      .map((line) => (ids.has(line.id) ? { ...line, ...now.get(line.id) } : line));
  client.setQueriesData<Found[] | InfiniteData<Found[]>>(
    { predicate: ({ queryKey }) => isList(queryKey) },
    (known) =>
      known && "pages" in known
        ? { ...known, pages: known.pages.map(fresh) }
        : known && fresh(known),
  );
  client.setQueriesData<Inside>(
    { predicate: ({ queryKey }) => INSIDE.includes(String(queryKey[0]) as never) },
    (known) => known && { ...known, files: fresh(known.files) },
  );
  client.setQueriesData<StorageParts>(
    { predicate: ({ queryKey }) => isStorage(queryKey) },
    (known) => {
      if (!known) return known;
      // Only there a folder has a size.
      const bytes = new Map(known.folders.map((folder) => [folder.id, folder.bytes]));
      const large = fresh(known.folders).map((it) => ({ ...it, bytes: bytes.get(it.id) ?? 0 }));
      return { ...known, files: fresh(known.files), folders: large };
    },
  );
  for (const query of folders()) {
    const known = listing(query);
    if (!known) continue;
    const here = items.filter(({ folder }) => folder?.id === query.queryKey[1]);
    const others = known.items.filter(({ id }) => !ids.has(id));
    const isAbove = known.way.some(({ id }) => ids.has(id));
    if (here.length || others.length < known.items.length || isAbove) {
      const way = known.way.map(({ id, name }) => ({ id, name: now.get(id)?.name ?? name }));
      const itself = known.itself && { ...known.itself, ...now.get(known.itself.id) };
      client.setQueryData(query.queryKey, { ...known, way, itself, items: [...others, ...here] });
    }
    if (isAbove) void client.invalidateQueries({ queryKey: query.queryKey, exact: true });
  }
}

/** What we know about a folder before the server answers: somebody just saw it in a list. */
export function guess(id: string): Pick<Listing, "way"> | undefined {
  for (const query of folders()) {
    const known = listing(query);
    const item = known?.items.find((one) => one.id === id);
    if (known && item) return { way: [...known.way, { id, name: item.name }] };
  }
}

/** One of the folders above, as a link. */
export interface Crumb {
  href: string;
  name: string;
  /** Its ID, if something can be put into it. */
  folder?: string;
}

/** The top folder of a drive has no name of its own. */
export const nameOfTop = (id: string, drives: Drive[] = []) =>
  drives.find(({ folder, isMine }) => folder === id && !isMine)?.name ?? m.my_files();

/** A folder as a link. */
export const crumbOf = ({ id, name }: Above, drives?: Drive[]): Crumb => ({
  href: id === page.data.me?.folder ? "/" : `/folder/${id}`,
  name: name || nameOfTop(id, drives),
  folder: id,
});

export type Sort = "name" | "changedAt" | "bytes";
const names = new Intl.Collator(undefined, { numeric: true });

/** Folders first, always. They come sorted by name from the server. */
export function sorted<T extends Item>(items: T[], by: Sort, down: boolean): T[] {
  const byName = (a: T, b: T) => names.compare(a.name, b.name);
  const order = {
    name: byName,
    changedAt: (a: T, b: T) => Date.parse(a.changedAt) - Date.parse(b.changedAt) || byName(a, b),
    bytes: (a: T, b: T) => a.bytes - b.bytes || byName(a, b),
  }[by];
  const all = items.toSorted(down ? (a, b) => order(b, a) : order);
  return [...all.filter((item) => item.isFolder), ...all.filter((item) => !item.isFolder)];
}
