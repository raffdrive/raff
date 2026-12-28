import { proveAgain } from "#lib/prove.svelte.ts";

/** The server said no. */
export class Refused extends Error {
  readonly status: number;

  constructor(status: number, message?: string) {
    super(message);
    this.status = status;
  }
}

/** Some work takes longer than most: so many milliseconds. */
/** For whatever sends a mail: a mail server can take a while to answer. */
export const MAILS = { patience: 60_000 };

type Options = RequestInit & { patience?: number };

/** Every question to the server goes through here. */
export async function ask<T>(url: string, options: Options = {}): Promise<T> {
  let answer = await send(url, options);
  // Before something important the server wants to know again who this is. Then we ask once more.
  if (answer.status === 428 && (await proveAgain())) answer = await send(url, options);
  const text = await answer.text();
  if (answer.ok) return JSON.parse(text || "null");
  throw new Refused(answer.status, reason(text));
}

/** After 20 seconds of silence it is over, so nobody waits forever for a server that hangs. */
function send(url: string, { patience = 20_000, ...options }: Options) {
  const signals = [AbortSignal.timeout(patience), options.signal].filter((signal) => !!signal);
  return fetch(url, { ...options, signal: AbortSignal.any(signals) });
}

/** Not every no comes from Raff. A proxy in front of it may answer with a page. */
function reason(text: string): string | undefined {
  try {
    return JSON.parse(text).message;
  } catch {
    return undefined;
  }
}

export type ErrorType<_> = Error;
