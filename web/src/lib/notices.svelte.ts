/** Something short that was done or went wrong. It goes away by itself. */
export interface Notice {
  text?: string;
  error?: Error;
  /** For example to take it back. */
  action?: { text: string; run: () => void };
  /** It goes on right now. Then it stays until somebody tells how it ended. */
  isGoingOn?: boolean;
}

class Notices {
  now = $state.raw<Notice>();
}
export const notices = new Notices();

/** A new one takes the place of the last one: whoever does ten things reads only what is new. */
export function tell(notice: Notice) {
  notices.now = notice;
}
