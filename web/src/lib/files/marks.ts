import { anyOf } from "./reading.svelte.ts";

/** Nobody walks through more than this. */
const MOST = 10_000;

/** Every place with one of these words, in a text that is on the page. */
export function placesIn(box: Element, words: string[]): Range[] {
  const walker = document.createTreeWalker(box, NodeFilter.SHOW_TEXT);
  const nodes: { node: Node; from: number }[] = [];
  let text = "";
  while (walker.nextNode()) {
    nodes.push({ node: walker.currentNode, from: text.length });
    text += walker.currentNode.nodeValue;
  }
  const places: Range[] = [];
  let at = 0;
  /** Which of them has this letter? They only go forward. */
  const nodeOf = (letter: number) => {
    while (nodes[at + 1] && nodes[at + 1]!.from <= letter) at += 1;
    return nodes[at]!;
  };
  for (const { index, 0: found } of text.matchAll(new RegExp(anyOf(words), "giu"))) {
    if (places.length === MOST) break;
    const range = new Range();
    const [first, last] = [nodeOf(index), nodeOf(index + found.length - 1)];
    range.setStart(first.node, index - first.from);
    range.setEnd(last.node, index + found.length - last.from);
    places.push(range);
  }
  return places;
}

/** Marks them, and the one where somebody is in another colour. See app.css. */
export function mark(places: Range[], now?: Range) {
  CSS.highlights.set("found", new Highlight(...places.filter((one) => one !== now)));
  CSS.highlights.set("found-now", new Highlight(...(now ? [now] : [])));
}

/** Brings it into the middle of what can be seen. */
export function goTo(place: Range, box: Element) {
  const [there, seen] = [place.getBoundingClientRect(), box.getBoundingClientRect()];
  if (there.top >= seen.top && there.bottom <= seen.bottom) return;
  box.scrollBy({ top: there.top - seen.top - seen.height / 2 });
}
