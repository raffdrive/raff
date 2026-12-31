const CHANNEL = "proved";

let answer: ((proved: boolean) => void) | undefined = $state();
let question: Promise<boolean> | undefined;

/** Opens the dialog "Is it still you?". False if the person closes it. */
export function proveAgain(): Promise<boolean> {
  if (question) return question;
  const other = new BroadcastChannel(CHANNEL);
  other.addEventListener("message", () => answer?.(true));
  question = new Promise<boolean>((resolve) => (answer = resolve)).finally(() => {
    other.close();
    answer = question = undefined;
  });
  return question;
}

/** For the window that was at the SSO: whoever waits for it can go on. */
export function tellProved() {
  const all = new BroadcastChannel(CHANNEL);
  // oxlint-disable-next-line unicorn/require-post-message-target-origin -- only for windows
  all.postMessage(true);
  all.close();
}

/** For the dialog: is somebody waiting for an answer? */
export const waiting = () => answer;
