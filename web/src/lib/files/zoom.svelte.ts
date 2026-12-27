/** Where the mouse or the fingers are. */
interface Point {
  clientX: number;
  clientY: number;
}

interface How {
  /** Shows it so big. What is at this point stays there. */
  show: (zoom: number, at: Point) => void;
  /** A picture: the wheel has nothing else to do, and a mouse can pull it. */
  isPicture?: boolean;
  least?: number;
}

/** Bigger than this, nobody sees more. */
const MOST = 10;
/** One press of a button, or one step of a wheel. */
const STEP = 1.25;
/** Two clicks or two taps on a place make it so big. */
const CLOSE = 2.5;

/** How big a file is shown: with buttons, keys, the wheel, two fingers or two clicks. */
export class Zoom {
  /** 1 is as big as there is room for. */
  now = $state(1);
  isOn = $state(false);
  #how: How | undefined;
  #box: HTMLElement | undefined;
  #frame = 0;
  /** What it will be in a moment. Whoever presses quickly goes on from there. */
  #aim = 1;

  /** For the element that scrolls. */
  begin = (how: How) => (box: HTMLElement) => {
    [this.#how, this.#box, this.isOn] = [how, box, true];
    const ended = new AbortController();
    const { signal } = ended;
    const hears = <K extends keyof HTMLElementEventMap>(
      name: K,
      run: (event: HTMLElementEventMap[K]) => void,
    ) => box.addEventListener(name, run, { signal, passive: false });

    hears("wheel", (event) => {
      // Two fingers that move apart on a touchpad come as a wheel with "Ctrl".
      const isAsked = event.ctrlKey || event.metaKey || (how.isPicture && isMouse(event));
      if (!isAsked) return;
      event.preventDefault();
      cancelAnimationFrame(this.#frame);
      const pixels = event.deltaMode ? event.deltaY * 33 : event.deltaY;
      this.#to(this.now * STEP ** Math.max(-1, Math.min(1, -pixels / 25)), event);
    });

    let before: ReturnType<typeof between>;
    const fingers = (event: TouchEvent) => {
      const next = between(event.touches);
      if (next) {
        event.preventDefault();
        cancelAnimationFrame(this.#frame);
      }
      if (next && before) {
        box.scrollBy(before.clientX - next.clientX, before.clientY - next.clientY);
        this.#to((this.now * next.apart) / before.apart, next);
      }
      before = next;
    };
    for (const name of ["touchstart", "touchmove", "touchend", "touchcancel"] as const)
      hears(name, fingers);

    let down: PointerEvent | undefined;
    let last: PointerEvent | undefined;
    let first: PointerEvent | undefined;
    hears("pointerdown", (event) => {
      down = last = event;
      if (how.isPicture && event.pointerType === "mouse" && event.button === 0)
        box.setPointerCapture(event.pointerId);
    });
    hears("pointermove", (event) => {
      if (!last || !box.hasPointerCapture(event.pointerId)) return;
      box.scrollBy(last.clientX - event.clientX, last.clientY - event.clientY);
      last = event;
    });
    hears("pointercancel", () => (down = last = first = undefined));
    hears("pointerup", (event) => {
      const isPress = down && isNear(down, event) && event.button === 0;
      const isSecond = isPress && first && isNear(first, event);
      const isQuick = first && event.timeStamp - first.timeStamp < 350;
      down = last = undefined;
      first = isPress ? event : undefined;
      // With a mouse, two clicks on a word of a page select it.
      if (!isSecond || !isQuick || !(how.isPicture || event.pointerType === "touch")) return;
      first = undefined;
      this.to(this.now > 1 ? 1 : CLOSE, event);
    });

    return () => {
      ended.abort();
      cancelAnimationFrame(this.#frame);
      this.isOn = false;
      this.#how = this.#box = undefined;
      this.now = this.#aim = 1;
    };
  };

  in = () => this.to(this.#aim * STEP);
  out = () => this.to(this.#aim / STEP);
  fit = () => this.to(1);

  /** Slowly enough to see where it goes. */
  to(zoom: number, at?: Point) {
    cancelAnimationFrame(this.#frame);
    const box = this.#box?.getBoundingClientRect();
    if (!box) return;
    const middle = { clientX: box.x + box.width / 2, clientY: box.y + box.height / 2 };
    if (!this.#how?.isPicture || matchMedia("(prefers-reduced-motion: reduce)").matches)
      return this.#to(zoom, at ?? middle);
    const aim = this.#within(zoom);
    const [from, by, began] = [this.now, aim / this.now, performance.now()];
    const next = (now: number) => {
      const part = Math.min(1, Math.max(0, now - began) / 160);
      this.#to(part < 1 ? from * by ** (1 - (1 - part) ** 3) : aim, at ?? middle);
      this.#aim = aim;
      if (part < 1) this.#frame = requestAnimationFrame(next);
    };
    this.#aim = aim;
    this.#frame = requestAnimationFrame(next);
  }

  #within = (zoom: number) => Math.min(MOST, Math.max(this.#how?.least ?? 1, zoom));

  #to(zoom: number, at: Point) {
    const next = this.#within(zoom);
    // Close to it is it. Otherwise nobody gets back to exactly there.
    const near = Math.abs(next - 1) < 0.02 && zoom !== this.now ? 1 : next;
    this.#how?.show(near, at);
    this.now = this.#aim = near;
  }
}

/** The steps of a wheel are the same everywhere. A touchpad moves it smoothly instead. */
const isMouse = (event: WheelEvent) =>
  !event.deltaX && (event as WheelEvent & { wheelDeltaY: number }).wheelDeltaY % 120 === 0;

const isNear = (one: Point, other: Point) =>
  Math.hypot(one.clientX - other.clientX, one.clientY - other.clientY) < 24;

/** The middle of two fingers, and how far they are apart. */
function between([one, other]: TouchList) {
  if (!one || !other) return undefined;
  return {
    clientX: (one.clientX + other.clientX) / 2,
    clientY: (one.clientY + other.clientY) / 2,
    apart: Math.hypot(one.clientX - other.clientX, one.clientY - other.clientY),
  };
}
