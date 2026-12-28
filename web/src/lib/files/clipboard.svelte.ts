import type { At, Line } from "./actions.ts";

interface Kept {
  items: Line[];
  isCut: boolean;
  at: At;
  /** Their names, as they are in the clipboard of the computer. Nothing if it did not take them. */
  text?: string;
}

/** What somebody copied or cut with the keyboard, until they paste it somewhere else. */
class Clipboard {
  now = $state.raw<Kept>();

  /** The computer copies too: only the names, so a text field or another program gets something. */
  write({ clipboardData }: ClipboardEvent) {
    if (!this.now || !clipboardData) return false;
    const text = this.now.items.map(({ name }) => name).join("\n");
    clipboardData.setData("text/plain", text);
    this.now = { ...this.now, text };
    return true;
  }

  /** Nothing, if somebody copied something else since then. */
  read({ clipboardData }: ClipboardEvent) {
    const text = clipboardData?.getData("text/plain").replaceAll("\r\n", "\n");
    if (this.now?.text !== undefined && this.now.text !== text) this.now = undefined;
    return this.now;
  }
}
export const clipboard = new Clipboard();
