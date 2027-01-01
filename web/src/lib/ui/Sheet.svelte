<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import { type Snippet, tick } from "svelte";
  import { m } from "#lib/texts.ts";
  import IconButton from "./IconButton.svelte";

  let {
    title,
    onclose,
    onopen,
    kind = "middle",
    stays = false,
    hasX = false,
    isWide = false,
    children,
  }: {
    title: string;
    onclose: () => void;
    onopen?: (box: HTMLElement) => void;
    /**
     * `menu` and `drawer` come from below on the phone, and can be pulled down. On a bigger screen a
     * menu lies where `--x` and `--y` say. Pressing next to them closes them, and does nothing else.
     * `side` too, but there it stands at the end of a bigger screen, like the panel beside a list.
     * `middle` is for typing and deciding: nothing gets lost by a press next to it.
     */
    kind?: "menu" | "drawer" | "side" | "middle";
    /** Only its own button closes it. For something that nobody sees a second time. */
    stays?: boolean;
    /** For a window where every press counts at once, so no button at its end would do anything. */
    hasX?: boolean;
    /** Two columns on a bigger screen. */
    isWide?: boolean;
    children: Snippet<[leave: () => void]>;
  } = $props();

  const id = $props.id();
  const isDrawer = $derived(kind !== "middle");
  let sheet: HTMLDialogElement;
  let box: HTMLElement;
  let isLeaving = $state(false);

  function open() {
    const opener = document.activeElement as HTMLElement | null;
    const around = sheet.parentElement?.closest("dialog") ?? document.getElementById("content");
    sheet.showModal();
    if (isDrawer) sheet.focus({ preventScroll: true });
    onopen?.(box);
    sheet.scrollTop = sheet.scrollHeight;
    // What opened it can be gone by now, for example the button "Remove".
    return () => {
      const back = opener?.isConnected ? opener : around;
      back?.focus({ preventScroll: true });
    };
  }

  /** On the phone it slides away first. */
  async function leave() {
    if (isLeaving) return;
    isLeaving = true;
    await tick();
    await Promise.allSettled(sheet?.getAnimations().map(({ finished }) => finished) ?? []);
    onclose();
  }

  // Pulling the drawer is scrolling: at the end all of it is there, and at the beginning nothing.
  function onscroll() {
    if (!box) return; // one more can come when it is already gone
    const part = sheet.scrollTop / box.offsetHeight;
    sheet.style.setProperty("--part", `${part}`);
    if (part < 0.01 && !isLeaving) onclose();
  }

  const isBeside = (event: Event) => !box.contains(event.target as Node);
</script>

<!-- The browser's own dialog: nothing behind it can be pressed, Escape or "back" closes it, and Tab
     stays inside. It is as big as the screen, and the box lies in it. -->
<dialog
  bind:this={sheet}
  {@attach open}
  aria-labelledby={id}
  tabindex="-1"
  closedby={stays ? "none" : undefined}
  {onclose}
  oncancel={(event) => {
    event.preventDefault();
    if (!stays) void leave();
  }}
  onclick={(event) => isDrawer && isBeside(event) && leave()}
  oncontextmenu={(event) => {
    if (!isDrawer || !isBeside(event)) return;
    event.preventDefault();
    void leave();
  }}
  onscroll={isDrawer ? onscroll : undefined}
  class={[
    "fixed inset-0 m-0 h-dvh max-h-none w-full max-w-none overflow-hidden overscroll-contain bg-transparent text-ink outline-none transition backdrop:bg-shade backdrop:opacity-(--part,1) backdrop:transition-opacity starting:backdrop:opacity-0",
    isDrawer
      ? "max-tablet:snap-y max-tablet:snap-mandatory max-tablet:overflow-y-auto max-tablet:[scrollbar-width:none] max-tablet:starting:[translate:0_100%] tablet:grid tablet:place-items-center tablet:starting:opacity-0"
      : "grid place-items-center starting:[translate:0_0.5rem] starting:opacity-0",
    (kind === "menu" || kind === "side") && "tablet:backdrop:bg-transparent",
    isLeaving && "max-tablet:translate-y-full max-tablet:backdrop:opacity-0",
  ]}
>
  {#if isDrawer}<div class="h-dvh snap-start tablet:hidden"></div>{/if}
  <div
    bind:this={box}
    class={[
      "flex max-h-[calc(100dvh-2rem-2*var(--safe-bottom))] flex-col rounded-panel border border-line bg-paper shadow-float",
      isDrawer &&
        "max-tablet:snap-end max-tablet:rounded-b-none max-tablet:border-x-0 max-tablet:border-b-0 max-tablet:pb-(--safe-bottom) max-tablet:shadow-[0_6rem_0_var(--color-paper)]",
      kind === "menu"
        ? "tablet:absolute tablet:max-w-[min(20rem,100vw-var(--x,0px)-0.5rem)] tablet:min-w-[min(13rem,100vw-var(--x,0px)-0.5rem)] tablet:top-(--y) tablet:left-(--x)"
        : kind === "side"
          ? "tablet:absolute tablet:inset-y-3 tablet:end-3 tablet:max-h-none tablet:w-95 tablet:bg-panel tablet:transition-[translate] tablet:starting:[translate:1.5rem] rtl:tablet:starting:[translate:-1.5rem]"
          : ["w-[min(100%-2rem,28rem)]", isWide && "desktop:w-[min(100%-2rem,52rem)]"],
      (kind === "drawer" || kind === "side") && "max-tablet:w-full",
      hasX && "relative",
    ]}
  >
    {#if isDrawer}
      <div class="mx-auto mt-2.5 h-1 w-10 shrink-0 rounded-full bg-mute/40 tablet:hidden"></div>
    {/if}
    <h2
      {id}
      class={[
        "shrink-0 px-6 pt-6 pb-2 text-subtitle font-semibold wrap-anywhere",
        isDrawer && "max-tablet:pt-3",
        hasX && "pe-16",
        kind === "menu" && "tablet:sr-only",
        kind === "side" && "sr-only", // the name stands in it, beside its icon
      ]}
    >
      {title}
    </h2>
    {@render children(() => void leave())}
    {#if hasX}
      <!-- Last, so the keyboard begins in the first field. -->
      <span class="absolute end-3 top-4">
        <IconButton icon={X} label={m.close()} onclick={onclose} />
      </span>
    {/if}
  </div>
</dialog>
