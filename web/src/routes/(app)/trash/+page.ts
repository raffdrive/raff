import { getMyDrivesQueryOptions } from "#lib/api/index.ts";
import { askAhead } from "#lib/client.ts";
import { trashOf } from "#lib/files/folder.ts";

export async function load({ parent }) {
  await parent(); // Only for somebody who may be here.
  const drives = await askAhead(getMyDrivesQueryOptions());
  const mine = drives?.find(({ isMine }) => isMine);
  if (mine) void askAhead(trashOf(mine.id));
}
