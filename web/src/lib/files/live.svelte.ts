import type { InfiniteData } from "@tanstack/svelte-query";
import { tick } from "svelte";
import { getMyNewsQueryKey, type News, seen, whatChanged } from "#lib/api/index.ts";
import { Refused } from "#lib/ask.ts";
import { client } from "#lib/client.ts";
import { allNews } from "#lib/news.ts";
import { isList, isStorage, patch } from "./folder.ts";

// What others change shows by itself. The page that somebody looks at asks every few seconds: that
// is one small question, works behind every proxy, and tells at the same time whether we are online.
const PAUSE = 3000;

/** The last thing we know. Everything after it is new for us. */
let place: string | undefined;
let timer: ReturnType<typeof setTimeout> | undefined;
let asking: Promise<void> | undefined;
let misses = 0;

export const live = $state({
  isOffline: false,
  /** So many news they have not seen, for the bell. */
  unseen: 0,
});

/** The first folder says where to begin. */
export function beginAt(token: string) {
  place ??= token;
}

/** Asks right now, for example after we changed something ourselves. */
export function askNow(): Promise<void> {
  clearTimeout(timer);
  // One that is on its way may have left before our change.
  asking = (asking ?? Promise.resolve()).then(ask);
  return asking;
}

async function ask() {
  try {
    let hasMore = true;
    while (hasMore) {
      const after = place;
      const news = await whatChanged({ after });
      // The first folder can say in the meantime where to begin. What changed since then is new too.
      if (after || !place) place = news.next;
      hasMore = news.hasMore;
      if (news.unseen !== live.unseen) {
        live.unseen = news.unseen;
        void client.invalidateQueries({ queryKey: getMyNewsQueryKey() });
      }
      if (news.startAgain) await client.invalidateQueries();
      else if (news.changes.length) {
        const changed = news.changes.map(({ item }) => item);
        patch(changed, news.items);
        void askListsAgain();
      }
    }
    if (live.isOffline) void client.refetchQueries({ type: "active", stale: true });
    misses = 0;
    live.isOffline = false;
  } catch (error) {
    if (error instanceof Refused && error.status === 401) location.assign("/login");
    // One lost question happens to everybody, and nobody needs to read about it.
    misses = error instanceof Refused ? 0 : misses + 1;
    live.isOffline = misses > 1 || !navigator.onLine;
  }
  asking = undefined;
  clearTimeout(timer);
  if (!document.hidden) timer = setTimeout(askNow, PAUSE);
}

/** They saw this one and all before it, on whichever device. */
export function sawNews(last: string) {
  live.unseen = 0;
  client.setQueryData<InfiniteData<{ news: News[] }>>(
    allNews.queryKey,
    (known) =>
      known && {
        ...known,
        pages: known.pages.map((page) => ({
          ...page,
          news: page.news.map((it) => ({ ...it, isSeen: true })),
        })),
      },
  );
  void seen({ last }).then(askNow, () => undefined);
}

/**
 * What is starred, shared, found or deleted, how full a drive is, and who may open what. What takes
 * the space is a lot of work for the server, so that only follows what somebody did here.
 */
export async function askListsAgain(isMine = false) {
  // First whatever is about a deleted file leaves the screen. Otherwise it asks about nothing.
  await tick();
  const details = /^(trash|\/api\/(drives|items|files|search|tags|admin\/storage$))/;
  void client.invalidateQueries({
    predicate: ({ queryKey }) =>
      !isStorage(queryKey) && (isList(queryKey) || details.test(String(queryKey[0]))),
  });
  void client.invalidateQueries({
    predicate: ({ queryKey }) => isStorage(queryKey),
    refetchType: isMine ? "active" : "none",
  });
}

const look = () => (document.hidden ? clearTimeout(timer) : void askNow());

/** Call once, in the layout of the app. */
export function followChanges() {
  $effect(() => {
    look();
    document.addEventListener("visibilitychange", look);
    addEventListener("online", look);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", look);
      removeEventListener("online", look);
    };
  });
}
