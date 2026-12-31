import { addTree, compare, IfExists, type Outcome } from "#lib/api/index.ts";
import { Refused } from "#lib/ask.ts";
import { tell } from "#lib/notices.svelte.ts";
import { explain } from "#lib/problem.ts";
import { m } from "#lib/texts.ts";
import { askNow } from "./live.svelte.ts";
import { Dead, forgetBig, sendBig, sendBundle } from "./sending.ts";

/** A file on this device, and where it goes. */
export interface Upload {
  file: File;
  /** With the folders it is in: `Trip/Day 1/boat.jpg`. */
  path: string;
  /** The ID of the folder that they go to. */
  folder: string;
  ifExists: IfExists;
  /** Its own mark, if another file was picked with the same name. */
  twin?: string;
  /** How much of a big one is there, from 0 to 1, if it was interrupted. */
  arrived?: number;
}

/** What was picked, with the folders it is in. Nothing if it cannot be read. */
export type Found = [path: string, file: File | "folder" | undefined];

export interface Failed {
  path: string;
  why: string;
  /** What to try again, if that makes sense. */
  upload?: Upload;
}

/** Bigger ones go alone, and even after closing the page they go on where they stopped. */
const BIG = 8 * 1024 * 1024;
/** Small ones go together, up to what the server takes at once. */
const MOST = { files: 1000, bytes: 30 * 1024 * 1024 };
/** So many things are on their way at the same moment. */
const LINES = 4;
/** A bundle should take about so long: then the time left is right, and little is lost if it breaks. */
const GOOD_TIME = 2000;

/** Several files, or a part of them. */
interface Load {
  files: number;
  bytes: number;
}
const NOTHING: Load = { files: 0, bytes: 0 };
const plus = (one: Load, more: Load, times = 1): Load => ({
  files: one.files + more.files * times,
  bytes: one.bytes + more.bytes * times,
});
const loadOf = (some: Upload[]): Load => ({
  files: some.length,
  bytes: some.reduce((all, { file }) => all + file.size, 0),
});
/** How long it takes goes by the bytes, and a little for every file, however small. */
const costOf = ({ files, bytes }: Load) => bytes + files * 20_000;

/** All uploads of this page. They go on while somebody looks at other folders. */
class Uploads {
  /** How many there are, and how many of them need nothing more. */
  all = $state(0);
  done = $state(0);
  /** Of those done: the server had them already, going by their size and date. */
  same = $state.raw<Upload[]>([]);
  /** Of those done: their name was taken, and somebody chose to leave them out. */
  skipped = $state(0);
  failed = $state.raw<Failed[]>([]);
  /** How many folders come with the files, and how many of them were not there before. */
  folders = $state(0);
  newFolders = $state(0);
  /** The folders that somebody chose for them. */
  to = $state.raw<string[]>([]);
  /** The browser gave only files, so nobody knows whether there were empty folders. */
  isWithoutEmpty = $state(false);
  /** From 0 to 1. */
  part = $derived.by(() => {
    const all = costOf(this.#load);
    return all ? Math.min(costOf(this.#arrived) / all, 1) : 0;
  });
  bytes = $derived.by(() => this.#load.bytes);
  bytesArrived = $derived.by(() => Math.min(this.#arrived.bytes, this.#load.bytes));
  /** Bytes in a second. */
  speed = $state<number>();
  secondsLeft = $state<number>();
  isPaused = $state(false);
  isWaiting = $state(false);
  isReading = $state(false);
  /** These are there already. What should happen with them? */
  question = $state.raw<{ paths: string[]; answer: (ifExists: IfExists) => void }>();
  /** Everything is done, and only the last sentence is still there. */
  isOver = $derived.by(
    () => this.isShown && !this.#adding && this.done + this.failed.length >= this.all,
  );
  isShown = $derived(this.all + this.folders > 0);
  isBusy = $derived(this.isShown && !this.isOver);

  #load = $state.raw(NOTHING);
  #arrived = $state.raw(NOTHING);
  /** What this page sent. Something that was there already is not a sign of a fast connection. */
  #sent = NOTHING;
  #adding = $state(0);
  #small: Upload[] = [];
  #big: Upload[] = [];
  #lines = 0;
  /** So many of them send a big one. */
  #bigLines = 0;
  #questions: Promise<unknown> = Promise.resolve();
  /** How full a bundle is, at most. Finds the right size for this connection by itself. */
  #fill = 0.1;
  #cancelled = new AbortController();
  #paused = new AbortController();
  #clock: ReturnType<typeof setInterval> | undefined;
  #screen: WakeLockSentinel | undefined;

  /** Uploads all of them into this folder, but nothing that is there already. */
  async add(folder: string, found: AsyncIterable<Found>, isWithoutEmpty = false) {
    if (this.isOver) this.clear();
    const { signal } = this.#cancelled;
    this.#adding += 1;
    this.isReading = true;
    this.to = [...this.to, folder];
    const uploads: Upload[] = [];
    const folders = new Set<string>();
    let count = 0;
    for await (const [path, file] of found) {
      if (signal.aborted) return;
      count += 1;
      if (file === "folder") folders.add(path);
      else if (file) uploads.push({ file, path, folder, ifExists: "newVersion" });
      else this.#leaveOut(path, m.upload_unreadable());
      if (file instanceof File) this.all += 1;
      // The page stays alive while a folder with 50,000 files is read.
      if (count % 500 === 0) await new Promise((next) => setTimeout(next));
    }
    this.isReading = false;
    if (!count) {
      this.#adding -= 1;
      return tell({ text: m.upload_empty() });
    }
    keepTwins(uploads);
    this.#load = plus(this.#load, loadOf(uploads));
    this.isWithoutEmpty ||= isWithoutEmpty;
    this.#follow();
    await this.#makeFolders(folder, folders, uploads, signal);
    if (signal.aborted) return;

    const taken: Upload[] = [];
    let known = 0;
    try {
      for (const part of parts(uploads)) {
        const list = part.map(({ path, file }) => ({
          path,
          bytes: file.size,
          changedAt: at(file),
        }));
        const there = await this.#untilItWorks(signal, () => compare(folder, list, { signal }));
        const same = there.same.map((at) => part[at]!);
        this.#finish(same);
        this.same = [...this.same, ...same];
        taken.push(...there.taken.map((at) => part[at]!));
        const others = new Set([...there.same, ...there.taken]);
        this.#go(part.filter((_, at) => !others.has(at)));
        known += part.length;
      }
    } catch (error) {
      if (signal.aborted) return;
      this.#fail(uploads.slice(known), error as Error);
    }
    if (taken.length) {
      const ifExists = await this.#ask(taken, signal);
      if (signal.aborted) return;
      if (ifExists === "skip") {
        this.skipped += taken.length;
        this.#finish(taken);
      } else {
        this.#go(taken.map((upload) => (upload.twin ? upload : { ...upload, ifExists })));
      }
    }
    this.#adding -= 1;
    this.#endIfOver();
  }

  /** They go first. The files would bring theirs along, but an empty folder has none. */
  async #makeFolders(to: string, folders: Set<string>, uploads: Upload[], signal: AbortSignal) {
    const full = new Set<string>();
    for (const { path } of uploads) {
      for (let up = above(path); up && !full.has(up); up = above(up)) full.add(up);
    }
    const all = [...new Set([...folders, ...full])].map((path) => ({ path }));
    this.folders += all.length;
    // If a full one cannot be there, its files say so.
    const leaveOut = ({ path }: { path: string }, why: string) =>
      full.has(path) || this.#leaveOut(path, why);
    for (const part of parts(all)) {
      const paths = part.map(({ path }) => path);
      try {
        const tree = await this.#untilItWorks(signal, () => addTree(to, paths, { signal }));
        this.newFolders += tree.new;
        for (const { at, why } of tree.failed) leaveOut(part[at]!, why);
      } catch (error) {
        if (signal.aborted) return;
        for (const it of part) leaveOut(it, explain(error as Error));
      }
    }
  }

  #leaveOut(path: string, why: string) {
    this.all += 1;
    this.failed = [...this.failed, { path, why }];
  }

  /** One question after the other: somebody can add more files before they answered. */
  #ask(taken: Upload[], signal: AbortSignal): Promise<IfExists> {
    const answer = this.#questions.then(() => {
      if (signal.aborted) return "skip";
      return new Promise<IfExists>((resolve) => {
        this.question = { paths: taken.map(({ path }) => path), answer: resolve };
      });
    });
    this.#questions = answer.then(() => (this.question = undefined));
    return answer;
  }

  pause() {
    this.isPaused = true;
    this.#paused.abort();
  }

  goOn() {
    this.isPaused = false;
    this.#paused = new AbortController();
    this.#go([]);
  }

  /** What arrived completely stays there. */
  cancel() {
    this.#cancelled.abort();
    for (const upload of this.#big) void forgetBig(upload);
    this.#paused.abort();
    this.question?.answer("skip");
    this.clear();
    void askNow();
  }

  /** Some programs change a file and keep its size and date. Whoever knows that can still send it. */
  sendSame() {
    const again = this.same;
    this.same = [];
    this.done -= again.length;
    this.#arrived = plus(this.#arrived, loadOf(again), -1);
    this.#follow();
    this.#go(again);
  }

  tryAgain() {
    const again = this.failed.flatMap(({ upload }) => upload ?? []);
    this.failed = this.failed.filter(({ upload }) => !upload);
    this.#load = plus(this.#load, loadOf(again));
    this.#follow();
    this.#go(again);
  }

  clear() {
    this.all = this.done = this.skipped = this.#adding = 0;
    this.folders = this.newFolders = 0;
    this.to = [];
    this.isWithoutEmpty = false;
    this.#load = this.#arrived = NOTHING;
    this.failed = [];
    this.same = [];
    this.#small = [];
    this.#big = [];
    this.isPaused = this.isWaiting = this.isReading = false;
    this.#cancelled = new AbortController();
    this.#paused = new AbortController();
    this.#follow(false);
  }

  #go(uploads: Upload[]) {
    for (const upload of uploads) (upload.file.size > BIG ? this.#big : this.#small).push(upload);
    this.#big.sort((one, other) => other.file.size - one.file.size);
    while (this.#lines < LINES && this.#hasMore()) void this.#line();
  }

  #hasMore = () => !this.isPaused && this.#small.length + this.#big.length > 0;

  async #line() {
    this.#lines += 1;
    while (this.#hasMore()) await this.#next();
    this.#lines -= 1;
    this.#endIfOver();
  }

  /** One bundle of small files, or one big file. */
  async #next() {
    const [{ signal }, cancelled] = [this.#paused, this.#cancelled.signal];
    // The biggest begins at once, beside the small ones. Otherwise all would wait for it at the end.
    const isSmall = this.#small.length > 0 && (this.#bigLines > 0 || !this.#big.length);
    const bundle = isSmall ? this.#take() : this.#big.splice(0, 1);
    if (!isSmall) this.#bigLines += 1;
    const [load, began] = [loadOf(bundle), performance.now()];
    let arrived = bundle[0]!.arrived ?? 0;
    const onprogress = (part: number, wasThere = false) => {
      this.#arrived = plus(this.#arrived, load, part - arrived);
      if (!wasThere) this.#sent = plus(this.#sent, load, Math.max(0, part - arrived));
      arrived = part;
    };
    try {
      const outcomes = await this.#untilItWorks(
        signal,
        (tries) => (isSmall ? sendBundle : sendBig)(bundle, signal, onprogress, tries),
        () => isSmall && onprogress(0),
        bundle,
      );
      onprogress(1);
      if (isSmall) this.#learn(bundle, performance.now() - began);
      this.#sort(bundle, outcomes);
    } catch (error) {
      if (cancelled.aborted) return isSmall ? undefined : void forgetBig(bundle[0]!);
      // The server keeps what it has of a big one.
      if (isSmall) onprogress(0);
      else bundle[0]!.arrived = arrived;
      if (signal.aborted) (isSmall ? this.#small : this.#big).unshift(...bundle);
      else this.#fail(bundle, error as Error);
    } finally {
      if (!isSmall) this.#bigLines -= 1;
    }
  }

  /** The next small files, all for the same folder. */
  #take(): Upload[] {
    const { folder } = this.#small[0]!;
    let [count, bytes] = [0, 0];
    for (const { file, folder: next } of this.#small) {
      bytes += file.size;
      const isFull = count >= MOST.files * this.#fill || bytes > MOST.bytes * this.#fill;
      if (count && (isFull || next !== folder)) break;
      count += 1;
    }
    return this.#small.splice(0, count);
  }

  #learn(bundle: Upload[], time: number) {
    const factor = Math.min(2, Math.max(0.3, GOOD_TIME / time));
    // The last one was not full, so it says nothing about a bigger one.
    if (factor > 1 && !this.#small.length && bundle.length < MOST.files * this.#fill) return;
    this.#fill = Math.min(1, Math.max(0.01, this.#fill * factor));
  }

  #sort(bundle: Upload[], outcomes: Outcome[]) {
    const failed = bundle.flatMap((upload, at) => {
      const why = outcomes[at]?.problem;
      return why ? { path: upload.path, upload, why } : [];
    });
    this.done += bundle.length - failed.length;
    if (failed.length) this.failed = [...this.failed, ...failed];
  }

  #finish(uploads: Upload[]) {
    this.done += uploads.length;
    this.#arrived = plus(this.#arrived, loadOf(uploads));
  }

  #fail(uploads: Upload[], error: Error) {
    // There is no room for the others either.
    const isFull = error instanceof Refused && error.status === 507;
    const all = isFull ? uploads.concat(this.#small, this.#big) : uploads;
    if (isFull) [this.#small, this.#big] = [[], []];
    const why = error instanceof Unreadable ? m.upload_unreadable() : explain(error);
    for (const upload of all) {
      this.#arrived = plus(this.#arrived, loadOf([upload]), -(upload.arrived ?? 0));
      upload.arrived = 0;
    }
    this.#load = plus(this.#load, loadOf(all), -1);
    this.failed = [...this.failed, ...all.map((upload) => ({ path: upload.path, upload, why }))];
  }

  /**
   * Without a connection it waits, however long that takes. The same thing can arrive twice that
   * way, because only the answer was lost. The server notices that and saves it once.
   */
  async #untilItWorks<T>(
    signal: AbortSignal,
    run: (tries: number) => Promise<T>,
    before?: () => void,
    reads: Upload[] = [],
  ) {
    for (let tries = 0; ; tries++) {
      try {
        signal.throwIfAborted();
        const answer = await run(tries);
        this.isWaiting = false;
        return answer;
      } catch (error) {
        if (signal.aborted || isFinal(error)) throw error;
        // It looks the same to the browser if a file is gone from this device.
        if (!(await canRead(reads))) throw new Unreadable();
        before?.();
        this.#fill = Math.max(0.01, this.#fill / 2);
        this.isWaiting = tries > 0;
        // It waited long enough already if it got stuck.
        const isStuck = error instanceof Dead && tries === 0;
        await pauseFor(isStuck ? 0 : Math.min(1000 * 2 ** tries, 10_000), signal);
      }
    }
  }

  #endIfOver() {
    if (!this.isOver) return;
    this.#follow(false);
    void askNow();
  }

  /** Counts how fast it is and how long it still takes, and keeps the screen of a phone on. */
  #follow(isOn = true) {
    if (!isOn) {
      clearInterval(this.#clock);
      this.#clock = this.speed = this.secondsLeft = undefined;
      void this.#screen?.release();
      this.#screen = undefined;
      return;
    }
    if (this.#clock) return;
    navigator.wakeLock?.request("screen").then(
      (screen) => (this.#screen = screen),
      () => undefined,
    );
    let last = this.#sent;
    let speed = NOTHING;
    // The first second only fills the memory of this device, and says nothing about the connection.
    let seconds = -1;
    this.#clock = setInterval(() => {
      const now = plus(this.#sent, last, -1);
      last = this.#sent;
      this.speed = this.secondsLeft = undefined;
      if (this.isPaused || this.isWaiting) return;
      seconds += 1;
      if (!seconds) return;
      speed = plus(speed, plus(now, speed, -1), 1 / Math.min(seconds, 10));
      if (seconds < 3) return;
      const left = costOf(plus(this.#load, this.#arrived, -1)) / costOf(speed);
      this.speed = speed.bytes;
      this.secondsLeft = Number.isFinite(left) ? left : undefined;
    }, 1000);
  }
}

export const uploads = new Uploads();

/** Two files from different places can have the same name. Whoever picked both wants both. */
function keepTwins(all: Upload[]) {
  const first = new Map<string, Upload>();
  for (const upload of all) {
    const path = upload.path.normalize();
    const twin = first.get(path);
    if (!twin) {
      first.set(path, upload);
      continue;
    }
    for (const one of [twin, upload]) {
      one.ifExists = "keepBoth";
      // They can have the same size and date too. One must never go on where the other one stopped.
      one.twin ??= crypto.randomUUID();
    }
  }
}

/** It was moved, changed or deleted on this device since it was picked. */
class Unreadable extends Error {}

/** Asking again would not change this answer. */
const isFinal = (error: unknown) =>
  error instanceof Refused &&
  (error.status < 500 || error.status === 507) &&
  ![423, 429].includes(error.status);

const canRead = (some: Upload[]) =>
  Promise.all(some.map(({ file }) => file.slice(0, 1).arrayBuffer())).then(
    () => true,
    () => false,
  );

export const at = (file: File) => new Date(file.lastModified).toISOString();

/** The folder it is in. */
const above = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf("/")));

/** The server takes 5000 at once, and reads at most a megabyte. */
function* parts<T extends { path: string }>(all: T[]) {
  let [part, letters]: [T[], number] = [[], 0];
  for (const upload of all) {
    letters += upload.path.length * 3 + 80;
    if (part.length === 5000 || (part.length && letters > 900_000)) {
      yield part;
      [part, letters] = [[], upload.path.length * 3 + 80];
    }
    part.push(upload);
  }
  if (part.length) yield part;
}

/** Shorter if the network comes back, or if nobody wants it any more. */
function pauseFor(time: number, signal: AbortSignal) {
  return new Promise<void>((resolve) => {
    const end = () => {
      clearTimeout(timer);
      removeEventListener("online", end);
      signal.removeEventListener("abort", end);
      resolve();
    };
    const timer = setTimeout(end, time);
    addEventListener("online", end);
    signal.addEventListener("abort", end);
  });
}
