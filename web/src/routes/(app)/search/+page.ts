import {
  getMySearchesQueryOptions,
  getSearchFiltersQueryOptions,
  getSearchInsideQueryOptions,
} from "#lib/api/index.ts";
import { askAhead } from "#lib/client.ts";
import { askedIn } from "#lib/files/search.ts";

export async function load({ parent, url }) {
  await parent(); // Only for somebody who may be here.
  const asked = askedIn(url.searchParams);
  void askAhead(getMySearchesQueryOptions());
  void askAhead(getSearchFiltersQueryOptions(asked));
  if (asked.text) void askAhead(getSearchInsideQueryOptions(asked));
}
