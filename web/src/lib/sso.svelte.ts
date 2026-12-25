import { createMutation } from "@tanstack/svelte-query";
import { leave, type Leave } from "#lib/api/index.ts";

/** Sends the browser to an SSO. */
export function createTrip(how: () => Leave) {
  // It stays busy after the answer, because the browser is on its way.
  let gone = $state<string>();
  const go = createMutation(() => ({
    mutationFn: (id: string) => leave(id, how()),
    onSuccess: ({ url }: { url: string }, id: string) => {
      gone = id;
      location.assign(url);
    },
  }));
  return {
    to: (id: string) => go.mutate(id),
    isOnTheWayTo: (id: string) => gone === id || (go.isPending && go.variables === id),
    get error() {
      return go.error;
    },
    /** Which one the error is about. */
    get last() {
      return go.variables;
    },
  };
}
