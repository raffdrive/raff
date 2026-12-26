import { redirect } from "@sveltejs/kit";
import { askStart } from "#lib/client.ts";

// Everything in this folder needs a login.
export async function load({ url }) {
  const { isSetUp, me, sso, onlySso, scansFiles } = await askStart();
  if (!isSetUp) redirect(307, "/setup");
  if (!me) redirect(307, `/login?to=${encodeURIComponent(url.pathname + url.search)}`);
  return { me, sso, onlySso, scansFiles };
}
