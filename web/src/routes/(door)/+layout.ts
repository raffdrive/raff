import { redirect } from "@sveltejs/kit";
import { askStart } from "#lib/client.ts";

// The way in: for a new Raff the setup, otherwise the login.
export async function load({ url }) {
  const { isSetUp, me } = await askStart();
  if (me) redirect(307, "/");
  const here = isSetUp ? "/login" : "/setup";
  if (url.pathname !== here) redirect(307, here);
}
