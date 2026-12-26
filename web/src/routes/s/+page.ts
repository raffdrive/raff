import { askStart } from "#lib/client.ts";

/** A public link. Whoever has it needs no account. */
export async function load() {
  const { scansFiles } = await askStart();
  return { scansFiles };
}
