import { getMyTagsQueryOptions, getTaggedQueryOptions } from "#lib/api/index.ts";
import { askAhead } from "#lib/client.ts";

export async function load({ parent, params }) {
  await parent(); // Only for somebody who may be here.
  void askAhead(getMyTagsQueryOptions());
  void askAhead(getTaggedQueryOptions(params.id));
}
