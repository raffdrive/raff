import type { News } from "#lib/api/index.ts";
import { isZip } from "#lib/files/kinds.ts";
import { m } from "#lib/paraglide/messages.js";

/** One of the news. In a message on the device it can stand for some more of the same kind. */
export type Told = News & { others?: number };

const words: Record<News["kind"], { title: (it: Told) => string; text?: (it: Told) => string }> = {
  shared: {
    title: ({ by, name, others }) => {
      const who = by ?? m.news_somebody();
      return others
        ? m.news_shared_more({ who, count: others + 1 })
        : m.news_shared({ who, name: name ?? "" });
    },
  },
  newDevice: {
    title: ({ name }) => m.news_device({ device: name ?? "" }),
    text: () => m.news_device_text(),
  },
  virus: {
    title: ({ name }) => m.news_virus({ name: name ?? "" }),
    text: ({ item }) => (item ? m.news_virus_text() : m.news_virus_other()),
  },
  diskLow: { title: () => m.news_disk_low(), text: () => m.news_disk_low_text() },
  diskFull: { title: () => m.news_disk_full(), text: () => m.news_disk_full_text() },
  damaged: {
    title: ({ count }) => m.news_damaged({ count: count ?? 1 }),
    text: () => m.news_damaged_text(),
  },
  scannerGone: { title: () => m.news_scanner(), text: () => m.news_scanner_text() },
};

export const titleOf = (news: Told) => words[news.kind].title(news);
export const textOf = (news: Told) => words[news.kind].text?.(news);

/** What a message on the device opens. More than one thing: the whole list. */
export const hrefOf = (news: Told) => (!news.others && placeOf(news)) || "/notifications";

/** Where it leads. Nothing if there is nothing to open. */
export function placeOf({ kind, item, folder, isFolder, name }: News) {
  if (kind === "newDevice") return "/settings#devices";
  if (kind === "virus") return item && folder ? `/folder/${folder}?open=${item}` : undefined;
  if (kind !== "shared") return "/admin/server";
  if (!item) return undefined;
  if (isFolder) return `/folder/${item}`;
  return isZip({ name: name ?? "", isFolder }) ? `/zip/${item}` : `/shared?open=${item}`;
}
