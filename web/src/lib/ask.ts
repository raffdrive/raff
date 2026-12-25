import { proveAgain } from "#lib/prove.svelte.ts";

/** The server said no. */
export class Refused extends Error {
  readonly status: number;

  constructor(status: number, message?: string) {
    super(message);
    this.status = status;
  }
}

/** Every question to the server goes through here. */
export async function ask<T>(url: string, options?: RequestInit): Promise<T> {
  let answer = await fetch(url, options);
  // Before something important the server wants to know again who this is. Then we ask once more.
  if (answer.status === 428 && (await proveAgain())) answer = await fetch(url, options);
  const text = await answer.text();
  if (answer.ok) return JSON.parse(text || "null");
  throw new Refused(answer.status, reason(text));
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
