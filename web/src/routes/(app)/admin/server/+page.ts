import {
  getGetAddressQueryOptions,
  getListKeepsQueryOptions,
  getSsoSettingsQueryOptions,
  getStorageSettingsQueryOptions,
} from "#lib/api/index.ts";
import { askAhead } from "#lib/client.ts";

export async function load({ parent }) {
  await parent(); // Only for somebody who may be here.
  void askAhead(getGetAddressQueryOptions());
  void askAhead(getSsoSettingsQueryOptions());
  void askAhead(getStorageSettingsQueryOptions());
  void askAhead(getListKeepsQueryOptions());
}
