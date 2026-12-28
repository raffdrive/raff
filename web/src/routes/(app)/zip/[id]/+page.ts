import { askAhead } from "#lib/client.ts";
import { insideOf } from "#lib/files/zip.ts";

export async function load({ parent, params, url }) {
  await parent(); // Only for somebody who may be here.
  void askAhead(insideOf(params.id, url.searchParams.get("folder") ?? ""));
  return { zip: params.id };
}
