import {
  type FetchQueryOptions,
  type InferDataFromTag,
  MutationCache,
  QueryCache,
  QueryClient,
  type QueryKey,
} from "@tanstack/svelte-query";
import { getStartQueryOptions } from "#lib/api/index.ts";
import { Refused } from "#lib/ask.ts";

/** This device was logged out. The page is loaded anew, so nothing of the last person stays. */
function goToLogin(error: Error) {
  if (error instanceof Refused && error.status === 401) location.assign("/login");
}

/** Everything the server told us, shared by all screens. */
export const client: QueryClient = new QueryClient({
  queryCache: new QueryCache({ onError: goToLogin }),
  mutationCache: new MutationCache({
    onError: goToLogin,
    // After every change, whatever is on the screen is asked again.
    onSuccess: () => Promise.all([client.invalidateQueries(), askAhead(who)]),
  }),
  defaultOptions: {
    queries: {
      // What was asked a moment ago, when the mouse reached the link, is still good.
      staleTime: 5_000,
      // What somebody saw in the last hour is there at once, and is asked again behind it.
      gcTime: 3_600_000,
      // The server said no: asking again changes nothing. No answer: maybe the next one works.
      retryDelay: 500,
      retry: (times, error) => times < 2 && !(error instanceof Refused && error.status < 500),
    },
  },
});

/**
 * For a small change that nearly always works: the screen shows it at once, and the server hears of
 * it behind that. If it says no, everything is as before, and the screen tells why.
 */
export function atOnce<Key extends QueryKey, Input>(
  queryKey: Key,
  change: (shown: Shown<Key>, input: Input) => Shown<Key>,
) {
  return {
    async onMutate(input: Input) {
      await client.cancelQueries({ queryKey });
      const before = client.getQueryData<Shown<Key>>(queryKey);
      if (before) client.setQueryData<Shown<Key>>(queryKey, change(before, input));
      return { before };
    },
    onError(_error: Error, _input: Input, saved?: { before: Shown<Key> | undefined }) {
      client.setQueryData<Shown<Key>>(queryKey, saved?.before);
      return client.invalidateQueries({ queryKey });
    },
  };
}
type Shown<Key extends QueryKey> = InferDataFromTag<unknown, Key>;

/** Asks for something a screen will need soon. If that fails, the screen asks again and tells. */
export function askAhead<T>(question: FetchQueryOptions<T>) {
  return client.query(question).catch(() => undefined);
}

const who = { ...getStartQueryOptions(), staleTime: 0 };

/**
 * Who is logged in? It decides which screen opens, so it is asked again each time. But only the
 * very first screen waits for the answer; the others open with what we know.
 */
export function askStart() {
  void askAhead(who);
  return client.query({ ...who, staleTime: "static" });
}
