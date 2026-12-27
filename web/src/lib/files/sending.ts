import type { UploadOptions } from "tus-js-client";
import { type NewFile, type Outcome } from "#lib/api/index.ts";
import { Refused } from "#lib/ask.ts";
import { part } from "#lib/part.ts";
import { at, type Upload } from "./uploads.svelte.ts";

/** Nothing moves for so long: the connection is dead, even if the browser does not know it yet. */
const SILENCE = 60_000;
/** The server confirms so much at once. Smaller pieces are slower, most of all on a disk that turns. */
const PIECE = 64 * 1024 * 1024;

type Progress = (part: number, wasThere?: boolean) => void;
const isDead = () => new Error("the connection is dead");

/** Small files together. Not with `fetch`, because that cannot say how far it is. */
export function sendBundle(uploads: Upload[], signal: AbortSignal, onprogress: Progress) {
  const list = uploads.map(({ path, file, ifExists }): NewFile => ({
    path,
    ifExists,
    changedAt: at(file),
  }));
  const form = new FormData();
  form.append("files", JSON.stringify(list));
  for (const { file } of uploads) form.append("file", file);

  return new Promise<Outcome[]>((resolve, reject) => {
    const request = new XMLHttpRequest();
    const stop = () => request.abort();
    const watch = alarm(stop);
    request.open("POST", `/api/folders/${uploads[0]!.folder}/files`);
    request.upload.addEventListener("progress", ({ loaded, total }) => {
      watch.again();
      // The last bit is for the server, until it says that everything is saved.
      onprogress((loaded / total) * 0.95);
    });
    request.addEventListener("loadend", () => {
      watch.end();
      signal.removeEventListener("abort", stop);
      const { status, responseText } = request;
      if (status === 200) resolve(JSON.parse(responseText));
      else reject(status ? refused(status, responseText) : isDead());
    });
    signal.addEventListener("abort", stop);
    request.send(form);
  });
}

/** A big file goes in pieces, so it can go on after a break, tomorrow too. */
async function inPieces(upload: Upload, on: Partial<UploadOptions> = {}) {
  const { file, path, folder, ifExists, twin } = upload;
  const { Upload: Resumable } = await part(() => import("tus-js-client"));
  const sending = new Resumable(file, {
    endpoint: `/api/folders/${folder}/uploads`,
    chunkSize: PIECE,
    metadata: { path, ifExists, changedAt: at(file) },
    fingerprint: () =>
      Promise.resolve(["raff", folder, path, file.size, at(file), ifExists, twin].join(" ")),
    removeFingerprintOnSuccess: true,
    retryDelays: null, // whoever calls this tries again, for ever
    ...on,
  });
  const [before] = await sending.findPreviousUploads();
  if (before) sending.resumeFromPreviousUpload(before);
  return { sending, isKnown: !!before };
}

export async function sendBig([upload]: Upload[], signal: AbortSignal, onprogress: Progress) {
  let settle: { resolve: (outcomes: Outcome[]) => void; reject: (error: Error) => void };
  const outcome = new Promise<Outcome[]>((resolve, reject) => (settle = { resolve, reject }));
  let isFirst = true;
  const { sending } = await inPieces(upload!, {
    onProgress(sent, total) {
      watch.again();
      // Before it sends anything, it says how much the server has from the last time.
      onprogress((sent / total) * 0.99, isFirst);
      isFirst = false;
    },
    onError(error) {
      const answer = "originalResponse" in error ? error.originalResponse : null;
      settle.reject(answer ? refused(answer.getStatus(), answer.getBody()) : error);
    },
    onSuccess: () => settle.resolve([{ id: null, name: upload!.path, problem: null }]),
  });
  signal.throwIfAborted();
  const stop = () => {
    void sending.abort();
    settle.reject(isDead());
  };
  const watch = alarm(stop);
  signal.addEventListener("abort", stop);
  sending.start();
  return outcome.finally(() => {
    watch.end();
    signal.removeEventListener("abort", stop);
  });
}

/** Nobody wants it any more. What is on the server of it goes away, or it would take up room there. */
export async function forgetBig(upload: Upload) {
  const { sending, isKnown } = await inPieces(upload);
  // Without an answer the server forgets it by itself, after a week.
  if (isKnown) await sending.abort(true).catch(() => undefined);
}

function refused(status: number, body: string) {
  try {
    return new Refused(status, JSON.parse(body).message);
  } catch {
    return new Refused(status);
  }
}

function alarm(ring: () => void) {
  let timer = setTimeout(ring, SILENCE);
  return {
    again() {
      clearTimeout(timer);
      timer = setTimeout(ring, SILENCE);
    },
    end: () => clearTimeout(timer),
  };
}
