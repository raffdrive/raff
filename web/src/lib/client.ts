import {
  type FetchQueryOptions,
  MutationCache,
  QueryCache,
  QueryClient,
} from "@tanstack/svelte-query";
import { getStartQueryOptions } from "#lib/api/index.ts";
import { Refused } from "#lib/ask.ts";

/** This device was logged out. The page is loaded anew, so nothing of the last person stays. */
function goToLogin(error: Error) {
  if (error instanceof Refused && error.status === 401) location.assign("/login");
}

/**
 * Without a network, say so at once. Otherwise a button waits in silence, and what somebody gave up
 * long ago still happens when the network is back. It also helps at home, where Raff can be
 * reached without the internet.
 */
const offline = { networkMode: "always" } as const;

/** Everything the server told us, shared by all screens. */
export const client: QueryClient = new QueryClient({
  queryCache: new QueryCache({ onError: goToLogin }),
  mutationCache: new MutationCache({
    onError: goToLogin,
    // After every change, whatever is on the screen is asked again. Files do that by themselves.
    onSuccess: (_answer, _sent, _before, { meta }) =>
      meta?.isAboutFiles
        ? undefined
        : Promise.all([client.invalidateQueries(), askAhead({ ...who, staleTime: 0 })]),
  }),
  defaultOptions: {
    queries: {
      // What was asked a moment ago, when the mouse reached the link, is still good.
      staleTime: 5_000,
      // What somebody saw in the last hour is there at once, and is asked again behind it.
      gcTime: 3_600_000,
      // Otherwise it tells a screen only about what that screen has read before. What it reads for
      // the first time after an answer is then still what was true before the answer, for ever.
      notifyOnChangeProps: "all",
      // The server said no: asking again changes nothing. No answer: maybe the next one works. But
      // whoever waited 20 seconds for nothing should hear about it now, not after a minute.
      retryDelay: 500,
      retry: (times, error) =>
        times < 2 &&
        !(error instanceof Refused && error.status < 500) &&
        !(error instanceof DOMException),
      ...offline,
      refetchOnReconnect: true,
    },
    mutations: offline,
  },
});

/** Asks for something a screen will need soon. If that fails, the screen asks again and tells. */
export function askAhead<T>(question: FetchQueryOptions<T>) {
  return client.query(question).catch(() => undefined);
}

const who = getStartQueryOptions();

/**
 * Who is logged in, as far as we know? It decides which screen opens, and only the very first one
 * waits for the answer. The screens inside follow every later change by themselves.
 */
export const askStart = () => client.query({ ...who, staleTime: "static" });
