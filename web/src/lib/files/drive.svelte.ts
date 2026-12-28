import { goto } from "$app/navigation";
import { page } from "$app/state";
import type { Drive } from "#lib/api/index.ts";

/** Which drive a page is about. It stands in the address, so it stays after "Back" and a reload. */
export const chosenDrive = (all: Drive[]) => {
  const chosen = page.url.searchParams.get("drive");
  return all.find(({ id, isMine }) => (chosen ? id === chosen : isMine));
};

export const chooseDrive = ({ id, isMine }: Drive) =>
  void goto(isMine ? page.url.pathname : `?drive=${id}`, { replaceState: true, reset: false });
