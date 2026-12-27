import { page } from "$app/state";
import type { Line, Source } from "./actions.ts";
import { isDrawing, isDrawn } from "./kinds.ts";

/** Others wait until the virus scanner is done, and nobody sees a virus. */
const isReady = ({ scan }: Line) => (scan ? scan !== "infected" : !page.data.scansFiles);

/** For a row or a tile. The server makes it a moment after the file is there. */
export function smallOf(item: Line, source: Source): string | undefined {
  if (item.isFolder || !isReady(item)) return;
  if (item.hasSmall) return source.picture(item);
  if (isDrawing(item) && item.bytes < 500_000) return source.file(item.id, item.version);
}

/** For the whole screen. A big photo comes in a size that is there at once. */
export function largeOf(item: Line, source: Source): string | undefined {
  if (item.scan === "infected") return;
  if (item.hasLarge) return source.picture(item, true);
  return isDrawn(item) ? source.file(item.id, item.version) : undefined;
}
