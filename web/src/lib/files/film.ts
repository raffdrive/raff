/**
 * Plays a film or a song as it is if this browser can. If not, the server converts it while somebody
 * watches, and this here puts the pieces together.
 */

export interface Film {
  /** The file itself. */
  original: string;
  /** From this second on, converted. With `all`, also what most browsers know. */
  converted: (from: number, all: boolean) => string;
  onconvert: () => void;
  /** The server may know why, and may be only busy right now. */
  onfail: (why?: string, isBusy?: boolean) => void;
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

export function play(media: Media, { original, converted, onconvert, onfail }: Film) {
  const ended = new AbortController();
  const { signal } = ended;
  let isOriginal = true;
  let stop: (() => void) | undefined;

  /** Goes on at the same moment. */
  function convert(all: boolean, asked?: Asked) {
    const { currentTime, paused, playbackRate } = media;
    stop?.();
    isOriginal = false;
    if (!Pieces) return onfail(""); // an iPhone from before 2023
    onconvert();
    let hasFailed = false;
    stop = fromPieces(
      media,
      new Pieces(),
      (from) => askFor(converted(from, all), from),
      (why, isBusy) => {
        if (hasFailed) return;
        hasFailed = true;
        // What came was right, and still it did not know it. Then nothing stays as it was.
        if (!all && why === undefined) convert(true);
        else onfail(why, isBusy);
      },
      asked,
    );
    if (currentTime) media.currentTime = currentTime;
    media.playbackRate = playbackRate;
    if (!paused) media.play().catch(() => undefined); // an iPhone wants a new tap
  }

  /** A browser leaves out what it does not know, and says nothing. The server knows what is in it. */
  async function ask(wanted: "avc1" | "mp4a") {
    const from = media.currentTime;
    const asked = askFor(converted(from, false), from);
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

  media.addEventListener("error", () => isOriginal && convert(false), { signal });
  media.addEventListener("loadedmetadata", look, { signal });
  media.addEventListener("timeupdate", listen, { signal });
  media.src = original;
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
  fail: Film["onfail"],
  first = ask(media.currentTime),
) {
  const ended = new AbortController();
  const { signal } = ended;
  let buffer: SourceBuffer | undefined;
  let seconds = 0;
  let troubles = 0;
  /** What arrives right now: from where on, and how far it came. */
  let arriving: (Asked & { to: number }) | undefined;

  /** The part that is there without a gap around this moment. */
  function around(at: number) {
    const { buffered } = media;
    const parts = Array.from({ length: buffered.length }, (_, index) => ({
      from: buffered.start(index),
      to: buffered.end(index),
    }));
    return parts.find((part) => at < part.to && at > part.from - 1);
  }

  async function add(piece: Uint8Array<ArrayBuffer>) {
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
      if (!arriving?.stop.signal.aborted) await add(piece);
      return;
    }
    await next(buffer, "updateend");
  }

  async function load(asked: Asked) {
    arriving?.stop.abort();
    const { from, stop } = asked;
    const mine = { ...asked, to: from };
    arriving = mine;
    const isOver = () => stop.signal.aborted;
    try {
      const answer = await asked.answer;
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
        await add(value);
        if (isOver()) return;
        const { to } = around(mine.to) ?? mine;
        mine.to = Math.max(mine.to, to);
        troubles = 0;
        check(); // it may be a moment too late for where somebody is
        const most = () => (media.played.length || !media.paused ? AHEAD : BEFORE_PLAY);
        while (mine.to - Math.max(media.currentTime, from) > most() && !isOver()) await pause(250);
      }
      arriving = undefined;
      // It is the end, or the file is damaged and there is nothing after this.
      const isEnd = !seconds || mine.to > seconds - 1 || mine.to === from;
      if (isEnd && pieces.readyState === "open") pieces.endOfStream();
    } catch {
      if (isOver() || media.error) return;
      arriving = undefined;
      troubles += 1;
      if (troubles > 5) fail("");
      else setTimeout(check, troubles * 1000);
    }
  }

  /** Is everything there for the next seconds, or at least on its way? */
  function check() {
    if (signal.aborted) return;
    const at = media.currentTime;
    const part = around(at);
    if (part && at < part.from) media.currentTime = part.from;
    const from = part?.to ?? at;
    const isThere = part && (part.to - at > SOON || part.to > media.duration - 1);
    const isComing = arriving && arriving.from <= from + 1 && arriving.to > from - 5;
    if (!isThere && !isComing) void load(ask(from));
  }

  let jumped: ReturnType<typeof setTimeout>;
  function jump() {
    clearTimeout(jumped);
    jumped = setTimeout(check, 150); // somebody may still be pulling
  }
  media.addEventListener("seeking", jump, { signal });
  media.addEventListener("timeupdate", check, { signal });
  media.addEventListener("waiting", check, { signal });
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
