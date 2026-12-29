import {
  getMySearchesQueryOptions,
  getSearchFiltersQueryOptions,
  getSearchInsideQueryOptions,
  getSearchSimilarQueryOptions,
} from "#lib/api/index.ts";
import { askAhead } from "#lib/client.ts";
import { askedIn, canBeInside, canBeSimilar } from "#lib/files/search.ts";

export async function load({ parent, url }) {
  await parent(); // Only for somebody who may be here.
  const asked = askedIn(url.searchParams);
  void askAhead(getMySearchesQueryOptions());
  void askAhead(getSearchFiltersQueryOptions(asked));
  if (canBeInside(asked)) void askAhead(getSearchInsideQueryOptions(asked));
  if (canBeSimilar(asked)) void askAhead(getSearchSimilarQueryOptions(asked));
}
