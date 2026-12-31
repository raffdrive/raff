import type { Line } from "./actions.ts";

/** Where somebody is in a PDF or in code. Every file begins with a new one. */
export class Reading {
  /** Its first page can be seen, or it asks for its password. Until then, something stands for it. */
  isReady = $state(false);
  /** So much of the file is here already, in bytes. */
  coming = $state.raw<{ here: number; all: number }>();
  isSearching = $state(false);
  page = $state.raw<{ number: number; count: number }>();
  /** A search found these words in it, on this page. It opens there, with the words marked. */
  readonly wanted: string[];
  readonly at?: number;

  /** Something else is on top of it, such as the editor, and its keys mean that. */
  readonly isCovered: () => boolean;

  constructor(found?: Line, isCovered = () => false) {
    this.isCovered = isCovered;
    // Every second piece is one of the words, as it is written there.
    const words = found?.text?.filter((_, index) => index % 2) ?? [];
    this.wanted = [...new Set(words.map((word) => word.toLowerCase()))];
    this.at = found?.page ?? undefined;
    this.isSearching = this.wanted.length > 0;
  }
}

/** Any of these words, whatever signs are in them. */
export const anyOf = (words: string[]) =>
  words.map((word) => word.replaceAll(/[\\^$.*+?()[\]{}|/]/g, String.raw`\$&`)).join("|");
