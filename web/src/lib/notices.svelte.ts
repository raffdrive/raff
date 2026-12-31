/** Something short that was done or went wrong. It goes away by itself. */
export interface Notice {
  text?: string;
  /** Together with a text, this says why. */
  error?: Error;
  /** For example to take it back. */
  action?: { text: string; run: () => void };
  /** Somebody closed it. */
  onclose?: () => void;
  /** It goes on right now. Then it stays until somebody tells how it ended. */
  isGoingOn?: boolean;
  /** How much of that is done, from 0 to 1, if somebody knows. */
  part?: number;
}

class Notices {
  now = $state.raw<Notice>();
}
export const notices = new Notices();

/** A new one takes the place of the last one: whoever does ten things reads only what is new. */
export function tell(notice: Notice) {
  notices.now = notice;
}

/**
 * Tells what goes on, until the answer is called. Most of the time it takes no moment at all, and
 * then nobody has to read about it.
 */
export function tellWhile(about: () => { text: string; part?: number }): () => void {
  let isClosed = false;
  let mine: Notice | undefined;
  const show = () => {
    const isFree = !notices.now || notices.now === mine;
    const now = about();
    if (isClosed || !isFree || (notices.now && mine?.text === now.text)) return;
    mine = { ...now, isGoingOn: true, onclose: () => (isClosed = true) };
    tell(mine);
  };
  const clock = setInterval(show, 500);
  return () => {
    clearInterval(clock);
    if (mine && notices.now === mine) notices.now = undefined;
  };
}
