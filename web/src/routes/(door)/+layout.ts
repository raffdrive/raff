import { redirect } from "@sveltejs/kit";
import { askStart } from "#lib/client.ts";

// The way in: for a new Raff the setup, otherwise the login, or an invitation.
export async function load({ url }) {
  const { isSetUp, me, sso, onlySso } = await askStart();
  const invited = isSetUp && url.pathname === "/invited";
  // Here somebody who is logged in lets the app on this phone in.
  const isApp = isSetUp && url.pathname === "/app";
  if (isApp && !me) redirect(307, `/login?to=${encodeURIComponent(url.pathname + url.search)}`);
  if (me && !invited && !isApp) redirect(307, "/");
  const here = isSetUp ? "/login" : "/setup";
  if (!invited && !isApp && url.pathname !== here) redirect(307, here);
  return { me, sso, onlySso };
}
