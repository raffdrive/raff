import { MutationCache, QueryCache, QueryClient } from "@tanstack/svelte-query";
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
    onSuccess: () => client.invalidateQueries(),
  }),
  defaultOptions: {
    queries: {
      // The server said no: asking again changes nothing. No answer: maybe the next one works.
      retryDelay: 500,
      retry: (times, error) => times < 2 && !(error instanceof Refused && error.status < 500),
    },
  },
});

/** Who is logged in? Always asked again, because it decides which screen opens. */
export const askStart = () => client.query({ ...getStartQueryOptions(), staleTime: 0 });
