import { queryOptions } from "@tanstack/svelte-query";

/** Nobody reads more than this in a browser, and showing it would take long. */
export const MOST = 1_000_000;

export interface Text {
  text: string;
  /** It is written like nearly every text today. Only such a one can be changed without harm. */
  isUsual: boolean;
}

/** Windows writes two bytes for every letter now and then, and says so at the beginning. */
function alphabetOf([first, second]: Uint8Array) {
  if (first === 0xff && second === 0xfe) return "utf-16le";
  return first === 0xfe && second === 0xff ? "utf-16be" : undefined;
}

function read(bytes: Uint8Array, isWhole: boolean): Text {
  const alphabet = alphabetOf(bytes);
  if (alphabet) return { text: new TextDecoder(alphabet).decode(bytes), isUsual: false };
  try {
    // The invisible sign that some programs put before the text stays there. It was theirs.
    const strict = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
    return { text: strict.decode(bytes, { stream: !isWhole }), isUsual: true };
  } catch {
    return { text: new TextDecoder().decode(bytes), isUsual: false };
  }
}

/** What is written in a file, or its beginning. */
export const textAt = (src: string, bytes: number) =>
  queryOptions({
    queryKey: ["text", src],
    queryFn: async ({ signal }) => {
      const isWhole = bytes <= MOST;
      const headers = isWhole ? undefined : { range: `bytes=0-${MOST - 1}` };
      const answer = await fetch(src, { signal, headers });
      if (!answer.ok) throw new Error();
      return read(new Uint8Array(await answer.arrayBuffer()), isWhole);
    },
    staleTime: Infinity, // a version never changes
    gcTime: 60_000,
  });
