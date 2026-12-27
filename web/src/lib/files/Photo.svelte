<script lang="ts">
  import Skeleton from "#lib/ui/Skeleton.svelte";
  import type { Line, Source } from "./actions.ts";
  import { isDrawn } from "./kinds.ts";
  import { largeOf, smallOf } from "./pictures.ts";
  import type { Zoom } from "./zoom.svelte.ts";

  let {
    item,
    source,
    zoom,
    onfail,
  }: { item: Line; source: Source; zoom: Zoom; onfail: () => void } = $props();

  const src = $derived(source.file(item.id, item.version));
  /** The large picture is not there. Then the file itself has to do. */
  let isLost = $state(false);
  const large = $derived(isLost ? src : largeOf(item, source));
  const small = $derived(smallOf(item, source));
  /** Until then the small one is in its place. */
  let isThere = $state(false);

  /** How wide the picture is, if its height is 1. The small one already knows it. */
  let ratio = $state<number>();
  /** Somebody may turn or cut it. Until the new one is there, the old one stays as it was. */
  let measured: typeof item.version;
  function measure({ currentTarget }: Event) {
    if (ratio && measured === item.version) return;
    const { naturalWidth, naturalHeight } = currentTarget as HTMLImageElement;
    [ratio, measured] = [naturalWidth / naturalHeight || 1, item.version];
  }

  let paper: HTMLElement;
  function show(now: number, at: { clientX: number; clientY: number }) {
    const before = paper.getBoundingClientRect();
    paper.style.setProperty("--zoom", String(now));
    const after = paper.getBoundingClientRect();
    // What was at this point has moved so far.
    const by = after.width / before.width;
    paper.parentElement!.scrollBy({
      left: after.x + (at.clientX - before.x) * by - at.clientX,
      top: after.y + (at.clientY - before.y) * by - at.clientY,
      behavior: "instant",
    });
  }

  /** The large picture has 2048 pixels. Whoever comes closer wants to see all there are. */
  let width = $state(0);
  const isClose = $derived(large !== src && isDrawn(item) && width * devicePixelRatio > 2048);
</script>

<!-- As big as there is room, and white behind it, because many drawings are black on nothing. -->
<div class="@container-size size-full">
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (a large picture is moved with the arrow keys) -->
  <div
    tabindex={zoom.now > 1 ? 0 : undefined}
    data-scrolls
    class={[
      "grid size-full touch-pan-x touch-pan-y overflow-auto outline-offset-[-3px] [scrollbar-width:none]",
      zoom.now > 1 && "cursor-grab active:cursor-grabbing",
    ]}
    {@attach zoom.begin({ show, isPicture: true })}
  >
    <div
      bind:this={paper}
      bind:clientWidth={width}
      style:--ratio={ratio ?? 4 / 3}
      class={[
        "relative m-auto aspect-(--ratio) w-[calc((min(100cqw,100cqh*var(--ratio))-1rem)*var(--zoom,1))]",
        ratio && "bg-white",
      ]}
    >
      {#if !ratio}
        <Skeleton><span class="bone absolute inset-0"></span></Skeleton>
      {/if}
      {#if small && !isThere}
        <img
          src={small}
          alt=""
          draggable="false"
          class="absolute inset-0 size-full"
          onload={measure}
        />
      {/if}
      <img
        src={large}
        alt={item.name}
        draggable="false"
        class="absolute inset-0 size-full"
        onload={(event) => {
          measure(event);
          isThere = true;
        }}
        onerror={() => (large !== src && isDrawn(item) ? (isLost = true) : onfail())}
      />
      {#if isClose}
        <img {src} alt="" draggable="false" class="absolute inset-0 size-full" />
      {/if}
    </div>
  </div>
</div>
