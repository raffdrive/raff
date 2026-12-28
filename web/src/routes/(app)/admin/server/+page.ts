import {
  getGetAddressQueryOptions,
  getListKeepsQueryOptions,
  getMailSettingsQueryOptions,
  getSsoSettingsQueryOptions,
  getStorageSettingsQueryOptions,
  getTasksQueryOptions,
} from "#lib/api/index.ts";
import { askAhead } from "#lib/client.ts";

export async function load({ parent }) {
  await parent(); // Only for somebody who may be here.
  void askAhead(getTasksQueryOptions());
  void askAhead(getGetAddressQueryOptions());
  void askAhead(getSsoSettingsQueryOptions());
  void askAhead(getMailSettingsQueryOptions());
  void askAhead(getStorageSettingsQueryOptions());
  void askAhead(getListKeepsQueryOptions());
}
