import { getMyDrivesQueryOptions, getStoragePartsQueryOptions } from "#lib/api/index.ts";
import { askAhead } from "#lib/client.ts";

export async function load({ parent }) {
  await parent(); // Only for somebody who may be here.
  const drives = await askAhead(getMyDrivesQueryOptions());
  const mine = drives?.find(({ isMine }) => isMine);
  if (mine) void askAhead(getStoragePartsQueryOptions(mine.id));
}
