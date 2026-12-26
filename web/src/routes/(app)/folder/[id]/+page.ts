import { askAhead } from "#lib/client.ts";
import { folderOf } from "#lib/files/folder.ts";

export async function load({ parent, params }) {
  await parent(); // Only for somebody who may be here.
  void askAhead(folderOf(params.id));
  return { folder: params.id };
}
