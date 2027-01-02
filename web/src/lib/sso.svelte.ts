import { createMutation } from "@tanstack/svelte-query";
import { page } from "$app/state";
import { leave, type Leave } from "#lib/api/index.ts";

/** Nothing if the browser allows none. On the home screen of an iPhone nobody is logged in there. */
function openWindow() {
  if ("standalone" in navigator && navigator.standalone) return null;
  return window.open("about:blank", "", "popup,width=520,height=720");
}

/** Sends the browser to an SSO. */
export function createTrip(how: () => Leave) {
  // It stays busy after the answer, because the browser is on its way.
  let gone = $state<string>();
  // Who only proves who they are does that in a window beside this one. So nothing here gets lost,
  // and what they wanted to do goes on by itself.
  let beside: Window | null = null;
  const go = createMutation(() => ({
    mutationFn: (id: string) => {
      // The SSO still knows who just came back without success, and would send them here again.
      const another = how().another || page.url.searchParams.has("problem");
      return leave(id, { ...how(), another, ...(beside && { to: "/proved" }) });
    },
    onSuccess: ({ url }: { url: string }, id: string) => {
      if (beside) {
        beside.location.assign(url);
        return;
      }
      gone = id;
      location.assign(url);
    },
    onError: () => beside?.close(),
  }));
  return {
    to: (id: string) => {
      // The browser only allows it right after the click.
      beside = how().why === "confirm" ? openWindow() : null;
      go.mutate(id);
    },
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
