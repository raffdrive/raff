import { page } from "$app/state";
import {
  Filter,
  getSearchQueryKey,
  type Offer,
  search,
  type SearchFiltersParams,
} from "#lib/api/index.ts";

/** A search stands in the address, with the same words as in the API. */
export type Asked = SearchFiltersParams;

const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
const all = Object.values(Filter);

/** What this address asks for. */
export function askedIn(address: Pick<URLSearchParams, "get">): Asked {
  const filters = all.map((one) => [one, address.get(one)]).filter(([, value]) => value);
  const text = address.get("text")?.trim();
  return { ...(text && { text }), ...Object.fromEntries(filters), zone };
}
export const isNarrow = (asked: Asked) => all.some((one) => asked[one]);

/** For a search that begins anew. */
export const nothing = Object.fromEntries(["text", ...all].map((one) => [one, ""]));

/** From three days before until three days after, for what belongs together. */
export function daysAround(date: string): string {
  const day = (more: number) => {
    const then = new Date(date);
    then.setDate(then.getDate() + more);
    return then.toLocaleDateString("sv"); // "2026-03-14", as in the address
  };
  return `${day(-3)}..${day(3)}`;
}

type Change = Partial<Record<Filter | "text", string>>;

/** The search that is open with something else in it, or a new one. */
export function searchFor(change: Change): string {
  const isHere = page.url.pathname === "/search";
  const address = new URLSearchParams(isHere ? page.url.search : "");
  for (const one of ["open", "saved"]) address.delete(one);
  for (const [name, value] of Object.entries(change)) {
    if (value) address.set(name, value);
    else address.delete(name);
  }
  return `/search${address.size ? "?" : ""}${address}`;
}
export function searchWith({ filters, text }: Offer): string {
  for (const { filter, value, label } of filters) names.set(filter + value, label);
  return searchFor({
    ...Object.fromEntries(filters.map(({ filter, value }) => [filter, value])),
    text,
  });
}

/** What the server is about to say about a filter. Somebody just chose it by this name. */
export const names = new Map<string, string>();

const PAGE = 100;

/** Files and folders by their name, and by filters. More of them come when somebody gets there. */
export const namesOf = (asked: Asked) => ({
  queryKey: [...getSearchQueryKey(asked), "all"] as readonly unknown[],
  queryFn: ({ pageParam: skip, signal }: { pageParam: number; signal: AbortSignal }) =>
    search({ ...asked, skip }, { signal }),
  initialPageParam: 0,
  getNextPageParam: (last: unknown[], _all: unknown[], skip: number) =>
    last.length < PAGE ? undefined : skip + PAGE,
});
