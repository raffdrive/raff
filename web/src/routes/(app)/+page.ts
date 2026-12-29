import { getMySearchesQueryOptions, getRecentQueryOptions } from "#lib/api/index.ts";
import { askAhead } from "#lib/client.ts";
import { folderOf } from "#lib/files/folder.ts";

export async function load({ parent }) {
  const { me } = await parent();
  void askAhead(folderOf(me.folder));
  void askAhead(getRecentQueryOptions());
  void askAhead(getMySearchesQueryOptions());
  return { folder: me.folder };
}
