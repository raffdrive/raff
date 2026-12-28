import type { FetchQueryOptions } from "@tanstack/svelte-query";
import { lookInside, visitInside, type ZipFolder } from "#lib/api/index.ts";
import type { Line } from "./actions.ts";

/** What is in a zip, or in one folder of it. With the ID of a public link if a visitor asks. */
export const insideOf = (id: string, folder: string, link?: string) =>
  ({
    queryKey: ["inside", id, folder, link] as readonly unknown[],
    queryFn: ({ signal }) =>
      link ? visitInside(link, id, { folder }, { signal }) : lookInside(id, { folder }, { signal }),
    staleTime: 60_000,
  }) satisfies FetchQueryOptions<ZipFolder>;

/** As lines of any other folder. Nobody can change them, so there is not much to know. */
export const linesOf = ({ zip, items }: ZipFolder): Line[] =>
  items.map((item) => ({
    ...item,
    changedAt: item.changedAt ?? zip.changedAt,
    changedBy: null,
    // What the scanner said about the zip counts for everything in it.
    scan: zip.scan,
    // If somebody saves another zip in its place, the numbers mean other files.
    version: zip.version,
    sharedWith: 0,
    hasLink: false,
    isStarred: false,
    tags: [],
    hasSmall: false,
    hasLarge: false,
    fileKind: null,
  }));
