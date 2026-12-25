import { redirect } from "@sveltejs/kit";
import { askStart } from "#lib/client.ts";

// The way in: for a new Raff the setup, otherwise the login, or an invitation.
export async function load({ url }) {
  const { isSetUp, me, sso, onlySso } = await askStart();
  const invited = isSetUp && url.pathname === "/invited";
  if (me && !invited) redirect(307, "/");
  const here = isSetUp ? "/login" : "/setup";
  if (!invited && url.pathname !== here) redirect(307, here);
  return { me, sso, onlySso };
}
