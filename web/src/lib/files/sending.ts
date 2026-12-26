import { type NewFile, type Outcome } from "#lib/api/index.ts";
import { Refused } from "#lib/ask.ts";
import { at, type Upload } from "./uploads.svelte.ts";

/** Nothing moves for so long: the connection is dead, even if the browser does not know it yet. */
const SILENCE = 60_000;
/** The server confirms so much at once. Smaller pieces are slower, most of all on a disk that turns. */
const PIECE = 64 * 1024 * 1024;

type Progress = (part: number) => void;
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
export async function sendBig([upload]: Upload[], signal: AbortSignal, onprogress: Progress) {
  const { Upload: Resumable, DetailedError } = await import("tus-js-client");
  const { file, path, folder, ifExists } = upload!;
  signal.throwIfAborted();
  return new Promise<Outcome[]>((resolve, reject) => {
    const end = () => {
      watch.end();
      signal.removeEventListener("abort", stop);
    };
    const stop = () => {
      end();
      void sending.abort();
      reject(isDead());
    };
    const watch = alarm(stop);
    const sending = new Resumable(file, {
      endpoint: `/api/folders/${folder}/uploads`,
      chunkSize: PIECE,
      metadata: { path, ifExists, changedAt: at(file) },
      fingerprint: () => Promise.resolve(["raff", folder, path, file.size, at(file)].join(" ")),
      removeFingerprintOnSuccess: true,
      retryDelays: null, // whoever calls this tries again, for ever
      onProgress(sent, total) {
        watch.again();
        onprogress((sent / total) * 0.99);
      },
      onError(error) {
        end();
        const answer = error instanceof DetailedError ? error.originalResponse : null;
        reject(answer ? refused(answer.getStatus(), answer.getBody()) : error);
      },
      onSuccess() {
        end();
        resolve([{ id: null, name: path, problem: null }]);
      },
    });
    signal.addEventListener("abort", stop);
    void sending.findPreviousUploads().then(([before]) => {
      if (signal.aborted) return;
      if (before) sending.resumeFromPreviousUpload(before);
      sending.start();
    }, reject);
  });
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
