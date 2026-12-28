import {
  getDevicesQueryOptions,
  getMyMailsQueryOptions,
  getWaysQueryOptions,
} from "#lib/api/index.ts";
import { askAhead } from "#lib/client.ts";

export async function load({ parent }) {
  await parent(); // Only for somebody who may be here.
  void askAhead(getWaysQueryOptions());
  void askAhead(getMyMailsQueryOptions());
  void askAhead(getDevicesQueryOptions());
}
