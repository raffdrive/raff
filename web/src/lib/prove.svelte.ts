let answer: ((proved: boolean) => void) | undefined = $state();
let question: Promise<boolean> | undefined;

/** Opens the dialog "Is it still you?". False if the person closes it. */
export function proveAgain(): Promise<boolean> {
  question ??= new Promise<boolean>((resolve) => (answer = resolve)).finally(() => {
    answer = question = undefined;
  });
  return question;
}

/** For the dialog: is somebody waiting for an answer? */
export const waiting = () => answer;
