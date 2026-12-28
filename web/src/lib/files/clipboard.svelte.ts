import type { At, Line } from "./actions.ts";

/** What somebody copied or cut with the keyboard, until they paste it somewhere else. */
class Clipboard {
  now = $state.raw<{ items: Line[]; isCut: boolean; at: At }>();
}
export const clipboard = new Clipboard();
