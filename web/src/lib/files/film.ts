/**
 * Plays a film or a song as it is if this browser can. If not, the server converts it while somebody
 * watches, and this here puts the pieces together.
 */

import { m } from "#lib/texts.ts";

export interface Moment {
  at: number;
  isPlaying: boolean;
}

export interface Film {
  /** The file itself. */
  original: string;
  /** From this second on, converted. With `all`, also what most browsers know. */
  converted: (from: number, all: boolean) => string;
  /** Where somebody was when it failed the last time. */
  start?: Moment;
  onconvert: () => void;
  /** The connection broke, and it keeps trying. Or it is back. */
  onlost: (isLost: boolean) => void;
  /** The server may know why, and may be only busy right now. */
  onfail: (why: string | undefined, isBusy: boolean | undefined, moment: Moment) => void;
}

/** So many seconds are there before somebody needs them. Before they press "play", only a few. */
const [AHEAD, BEFORE_PLAY] = [60, 10];
/** When fewer are left, the next ones have to come. */
const SOON = 20;
/** Everything the server sends is this much later. */
const LATER = 1;

/** Only some of these are in every browser. */
type Media = HTMLMediaElement & {
  mozHasAudio?: boolean;
  webkitAudioDecodedByteCount?: number;
  audioTracks?: { length: number };
};
const { ManagedMediaSource: Pieces = globalThis.MediaSource } = globalThis as unknown as Record<
  string,
  typeof MediaSource | undefined
>;

const pause = (milliseconds: number) => new Promise((done) => setTimeout(done, milliseconds));
const next = (at: EventTarget, name: string) =>
  new Promise((done) => at.addEventListener(name, done, { once: true }));

/** What the server was asked for: from which second on, and what comes. */
interface Asked {
  from: number;
  answer: Promise<Response>;
  stop: AbortController;
}
function askFor(address: string, from: number): Asked {
  const stop = new AbortController();
  return { from, stop, answer: fetch(address, { signal: stop.signal }) };
}

/** No sound came out of it. Nobody says whether there is one that this browser does not know. */
function isSilent(media: Media) {
  if (media.mozHasAudio === false || media.audioTracks?.length === 0) return true;
  const { played } = media;
  return played.length > 0 && played.end(0) > played.start(0) + 0.3
    ? media.webkitAudioDecodedByteCount === 0
    : false;
}

export function play(media: Media, film: Film) {
  const { original, converted, start, onconvert, onlost } = film;
  const ended = new AbortController();
  const { signal } = ended;
  let isOriginal = true;
  let isUsed = false;
  /** A browser pauses a film that it does not know, before it says so. */
  let isPlaying = start?.isPlaying ?? false;
  let stop: (() => void) | undefined;

  /** Some browsers begin where the sound begins by themselves, and leave out what comes before. */
  const position = () => (isUsed ? media.currentTime : (start?.at ?? 0));
  const onfail = (why?: string, isBusy?: boolean) =>
    film.onfail(why, isBusy, { at: position(), isPlaying });

  /** Goes on at the same moment. */
  function convert(all: boolean, asked?: Asked) {
    const at = position();
    const { playbackRate } = media;
    // Somebody may have pressed "play" just now, and the event comes only a moment later.
    isPlaying ||= !media.paused;
    stop?.();
    isOriginal = false;
    if (!Pieces) return onfail(""); // an iPhone from before 2023
    onconvert();
    let hasFailed = false;
    stop = fromPieces(
      media,
      new Pieces(),
      (from) => askFor(converted(from, all), from),
      asked ?? askFor(converted(at, all), at),
      onlost,
      (why, isBusy) => {
        if (hasFailed) return;
        hasFailed = true;
        // What came was right, and still it did not know it. Then nothing stays as it was.
        if (!all && why === undefined) convert(true);
        else onfail(why, isBusy);
      },
    );
    if (at) media.currentTime = at;
    media.playbackRate = playbackRate;
    if (isPlaying) media.play().catch(() => undefined); // an iPhone wants a new tap
  }

  /** A browser leaves out what it does not know, and says nothing. The server knows what is in it. */
  async function ask(wanted: "avc1" | "mp4a") {
    const from = position();
    const asked = askFor(converted(from, false), from);
    signal.addEventListener("abort", () => asked.stop.abort());
    const answer = await asked.answer.catch(() => undefined);
    const hasIt = answer?.headers.get("content-type")?.includes(wanted);
    if (hasIt && isOriginal && !signal.aborted) convert(false, asked);
    else asked.stop.abort();
  }
  let hasAsked = false;
  function listen() {
    if (!isOriginal || hasAsked || !isSilent(media)) return;
    hasAsked = true;
    void ask("mp4a");
  }
  function look() {
    if (isOriginal && media instanceof HTMLVideoElement && media.videoWidth === 0) void ask("avc1");
    else listen();
  }

  function onerror() {
    if (!isOriginal) return;
    if (media.error?.code === MediaError.MEDIA_ERR_NETWORK) onfail(m.problem_no_answer(), true);
    else convert(false);
  }
  media.addEventListener("error", onerror, { signal });
  for (const name of ["play", "seeking"])
    media.addEventListener(name, () => (isUsed = true), { signal });
  for (const name of ["play", "pause"])
    media.addEventListener(name, () => (isPlaying = name === "play"), { signal });
  media.addEventListener("loadedmetadata", look, { signal });
  media.addEventListener("timeupdate", listen, { signal });
  media.src = original;
  if (start?.at) media.currentTime = start.at;
  if (start?.isPlaying) media.play().catch(() => undefined);
  return () => {
    ended.abort();
    stop?.();
    media.removeAttribute("src");
    media.load(); // it stops loading only like this
  };
}

function fromPieces(
  media: Media,
  pieces: MediaSource,
  ask: (from: number) => Asked,
  first: Asked,
  tellLost: Film["onlost"],
  fail: (why?: string, isBusy?: boolean) => void,
) {
  const ended = new AbortController();
  const { signal } = ended;
  let buffer: SourceBuffer | undefined;
  let seconds = 0;
  let troubles = 0;
  let isUsed = first.from > 0;
  /** What arrives right now: from where on, how far it came, and in how many pieces. */
  let arriving: (Asked & { to: number; count: number }) | undefined;

  function parts() {
    const { buffered } = media;
    const all = { length: buffered.length };
    return Array.from(all, (_, at) => ({ from: buffered.start(at), to: buffered.end(at) }));
  }
  /** The part that is there without a gap around this moment. */
  const around = (at: number) => parts().find((part) => at < part.to && at > part.from - 1);

  async function add(piece: Uint8Array<ArrayBuffer>, isOver: () => boolean) {
    if (!buffer) return;
    try {
      buffer.appendBuffer(piece);
    } catch (error) {
      if (!(error instanceof DOMException) || error.name !== "QuotaExceededError") throw error;
      // There is no more room. What somebody has seen can go.
      const seen = media.currentTime - 10;
      if (seen > 0) {
        buffer.remove(0, seen);
        await next(buffer, "updateend");
      }
      await pause(1000);
      if (!isOver()) await add(piece, isOver);
      return;
    }
    await next(buffer, "updateend");
  }

  async function load(asked: Asked) {
    arriving?.stop.abort();
    const { from, stop } = asked;
    const mine = { ...asked, to: from, count: 0 };
    arriving = mine;
    const isOver = () => stop.signal.aborted;
    try {
      const answer = await asked.answer;
      if (!isOver()) tellLost(false);
      if (!answer.ok || !answer.body) {
        const reason = await answer.json().catch(() => undefined);
        return isOver() || fail(reason?.message ?? "", answer.status >= 500);
      }
      if (pieces.readyState === "closed") await next(pieces, "sourceopen");
      if (isOver()) return;
      if (buffer) {
        if (pieces.readyState === "open") buffer.abort(); // half a piece from before
      } else {
        const kind = answer.headers.get("content-type") ?? "";
        if (!Pieces?.isTypeSupported(kind)) return fail("");
        buffer = pieces.addSourceBuffer(kind);
        buffer.timestampOffset = -LATER;
        seconds = Number(answer.headers.get("raff-seconds"));
        if (seconds) pieces.duration = seconds;
      }
      const reader = answer.body.getReader();
      for (;;) {
        const { done, value } = await reader.read();
        if (isOver()) return;
        if (done) break;
        await add(value, isOver);
        if (isOver()) return;
        const { to } = around(mine.to) ?? around(media.currentTime) ?? mine;
        mine.to = Math.max(mine.to, to);
        mine.count += 1;
        troubles = 0;
        check(); // it may be a moment too late for where somebody is
        const most = () => (isUsed ? AHEAD : BEFORE_PLAY);
        while (mine.to - Math.max(media.currentTime, from) > most() && !isOver()) await pause(250);
      }
      arriving = undefined;
      // It is the end, or the file is damaged and there is nothing after this.
      const isEnd = !seconds || mine.to > seconds - 1 || mine.to === from;
      if (isEnd && pieces.readyState === "open") pieces.endOfStream();
    } catch {
      if (isOver() || media.error) return;
      arriving = undefined;
      tellLost(true);
      troubles += 1;
      if (troubles > 5) fail("");
      else setTimeout(check, troubles * 1000);
    }
  }

  /** Is everything there for the next seconds, or at least on its way? */
  function check() {
    if (signal.aborted) return;
    const at = media.currentTime;
    // It came, and still there is nothing: only the sound begins here, and the picture later.
    const isGap = arriving && arriving.from <= at && arriving.count > 3;
    const part = around(at) ?? (isGap ? parts().find(({ from }) => from > at) : undefined);
    // Until somebody watches, the picture that stands for the film stays.
    if (part && at < part.from && isUsed) media.currentTime = part.from;
    const from = part?.to ?? at;
    const isThere = part && (part.to - at > SOON || part.to > media.duration - 1);
    const isComing = arriving && arriving.from <= from + 1 && arriving.to > from - 5;
    if (!isThere && !isComing) void load(ask(from));
  }

  let jumped: ReturnType<typeof setTimeout>;
  let lastJump = -Infinity;
  function jump() {
    isUsed = true;
    clearTimeout(jumped);
    // Somebody who pulls at the time line jumps many times.
    const isPulled = performance.now() - lastJump < 300;
    lastJump = performance.now();
    if (isPulled) jumped = setTimeout(check, 150);
    else check();
  }
  media.addEventListener("seeking", jump, { signal });
  media.addEventListener("timeupdate", check, { signal });
  media.addEventListener("waiting", check, { signal });
  media.addEventListener("play", () => ((isUsed = true), check()), { signal });
  addEventListener("online", check, { signal });
  media.addEventListener("error", () => fail(), { signal });
  media.disableRemotePlayback = true; // an iPhone plays pieces only like this
  const url = URL.createObjectURL(pieces);
  media.src = url;
  void load(first);
  return () => {
    ended.abort();
    arriving?.stop.abort();
    URL.revokeObjectURL(url);
  };
}

/**
 * The server lays 50 moments of a film into one picture, ten beside each other. Nothing happens if it
 * cannot: the time stands above the line either way.
 */
export async function scenesOf(address: string, seconds: number) {
  const picture = Object.assign(new Image(), { src: address });
  await picture.decode();
  const [width, height] = [picture.naturalWidth / 10, picture.naturalHeight / 5];
  return Array.from({ length: 50 }, (_, at) => ({
    url: address,
    startTime: (at / 50) * seconds,
    width,
    height,
    coords: { x: (at % 10) * width, y: Math.floor(at / 10) * height },
  }));
}
