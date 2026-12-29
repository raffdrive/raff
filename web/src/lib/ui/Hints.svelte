<script lang="ts">
  // What `title` says, in Raff's own look. While the mouse is there, the browser must not find it.
  let tip: HTMLElement;
  let words = $state("");
  let near: HTMLElement | undefined;
  let timer: ReturnType<typeof setTimeout>;

  function hide() {
    clearTimeout(timer);
    if (tip.matches(":popover-open")) tip.hidePopover();
  }

  function leave() {
    hide();
    if (near && !near.title) near.title = words;
    delete near?.dataset.hint;
    near = undefined;
  }

  function onpointerover({ target, pointerType, clientX: mouse }: PointerEvent) {
    if (pointerType !== "mouse") return;
    const at = (target as Element).closest?.<HTMLElement>("[title]:not([title='']), [data-hint]");
    if (at === near) return;
    leave();
    if (!at) return;
    near = at;
    words = at.title;
    at.removeAttribute("title");
    at.dataset.hint = "";
    timer = setTimeout(() => {
      if (!at.isConnected) return;
      tip.showPopover();
      const { left, width, top, bottom } = at.getBoundingClientRect();
      const { offsetWidth: wide, offsetHeight: high } = tip;
      const middle = width < 100 ? left + width / 2 : mouse;
      const x = Math.max(8, Math.min(middle - wide / 2, innerWidth - wide - 8));
      const y = bottom + high + 14 > innerHeight ? top - high - 6 : bottom + 6;
      tip.style.translate = `${x}px ${y}px`;
    }, 500);
  }
</script>

<svelte:window onscrollcapture={hide} onkeydowncapture={hide} onpointerdowncapture={hide} />
<svelte:document {onpointerover} onpointerleave={leave} />

<div
  bind:this={tip}
  popover="manual"
  aria-hidden="true"
  dir="auto"
  class="pointer-events-none fixed inset-auto top-0 left-0 m-0 max-w-80 rounded-control bg-ink px-2.5 py-1.5 text-small text-paper shadow-float transition-opacity wrap-anywhere starting:opacity-0"
>
  {words}
</div>
