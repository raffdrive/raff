import { redirect } from "@sveltejs/kit";

// The server refuses everybody else anyway. This only spares them an empty screen.
export async function load({ parent }) {
  if (!(await parent()).me.isAdmin) redirect(307, "/");
}
