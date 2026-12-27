<script lang="ts">
  import Flip from "@lucide/svelte/icons/triangles-centerline-dashed-vertical";
  import RotateLeft from "@lucide/svelte/icons/rotate-ccw";
  import RotateRight from "@lucide/svelte/icons/rotate-cw";
  import X from "@lucide/svelte/icons/x";
  import { createEditPicture, restoreVersion } from "#lib/api/index.ts";
  import { tell } from "#lib/notices.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import IconButton from "#lib/ui/IconButton.svelte";
  import type { Line, Source } from "./actions.ts";
  import { ALL, type Handle, mirrored, pull, turned } from "./crop.ts";
  import { isDrawn } from "./kinds.ts";
  import { askNow } from "./live.svelte.ts";
  import { largeOf } from "./pictures.ts";

  let {
    item: now,
    source,
    onclose,
  }: {
    item: Line;
    source: Source;
    /** With the ID of the file that it became, if it was saved. */
    onclose: (id?: string) => void;
  } = $props();

  // Once it is saved, the list has the new one. Until this closes, it still shows the changes.
  // svelte-ignore state_referenced_locally
  const [item, src, original] = [
    now,
    largeOf(now, source),
    isDrawn(now) ? source.file(now.id, now.version) : undefined,
  ];

  // The same order as on the server: mirrored, turned, cut, and then smaller.
  let isMirrored = $state(false);
  let turns = $state(0);
  let crop = $state.raw(ALL);
  let scale = $state(1);
  const isSideways = $derived(turns % 2 === 1);

  /** How big the picture is that somebody sees here, and how big it really is. */
  let seen = $state.raw({ width: 4, height: 3 });
  let isThere = $state(false);
  let full = $state.raw<typeof seen>();
  const sizeOf = ({ naturalWidth, naturalHeight }: HTMLImageElement) => ({
    width: naturalWidth || 1,
    height: naturalHeight || 1,
  });
  if (original) {
    const file = Object.assign(new Image(), { src: original });
    file.addEventListener("load", () => (full = sizeOf(file)));
  }
  const ratio = $derived(isSideways ? seen.height / seen.width : seen.width / seen.height);
  /** What is left of it, in real pixels. */
  const part = $derived.by(() => {
    if (!full) return undefined;
    const [width, height] = isSideways ? [full.height, full.width] : [full.width, full.height];
    return { width: (crop.right - crop.left) * width, height: (crop.bottom - crop.top) * height };
  });
  const pixels = (side: number) => Math.max(1, Math.round(side * scale));

  function turn(quarters: number) {
    turns = (turns + quarters) % 4;
    for (let count = 0; count < quarters; count++) crop = turned(crop);
  }
  function mirror() {
    // What was turned to the right before is turned to the left in a mirror.
    [isMirrored, turns, crop] = [!isMirrored, (4 - turns) % 4, mirrored(crop)];
  }

  let paper: HTMLElement;
  let held: { handle: Handle; from: typeof crop; x: number; y: number } | undefined;
  function onpointerdown(event: PointerEvent) {
    const frame = event.currentTarget as HTMLElement;
    const { handle } = (event.target as HTMLElement).dataset;
    if (event.button !== 0 || held) return;
    frame.setPointerCapture(event.pointerId);
    held = { handle: handle as Handle, from: crop, x: event.clientX, y: event.clientY };
  }
  function onpointermove({ clientX, clientY }: PointerEvent) {
    if (!held) return;
    const { width, height } = paper.getBoundingClientRect();
    const { handle, from, x, y } = held;
    crop = pull(from, handle, (clientX - x) / width, (clientY - y) / height);
  }
  const letGo = () => (held = undefined);

  const ways: Record<string, [number, number]> = {
    ArrowLeft: [-1, 0],
    ArrowRight: [1, 0],
    ArrowUp: [0, -1],
    ArrowDown: [0, 1],
  };
  function onkeydown(event: KeyboardEvent, handle: Handle) {
    const way = ways[event.key];
    if (!way) return;
    event.preventDefault();
    const step = event.shiftKey ? 0.1 : 0.01;
    crop = pull(crop, handle, way[0] * step, way[1] * step);
  }

  const corners: [Handle, string, () => string][] = [
    ["nw", "top-0 left-0 cursor-nwse-resize", m.corner_top_left],
    ["ne", "top-0 left-full cursor-nesw-resize", m.corner_top_right],
    ["sw", "top-full left-0 cursor-nesw-resize", m.corner_bottom_left],
    ["se", "top-full left-full cursor-nwse-resize", m.corner_bottom_right],
  ];
  /** Corners are enough for the keyboard. */
  const edges: [Handle, string][] = [
    ["n", "inset-x-5 -top-3 h-6 cursor-ns-resize"],
    ["s", "inset-x-5 -bottom-3 h-6 cursor-ns-resize"],
    ["w", "inset-y-5 -left-3 w-6 cursor-ew-resize"],
    ["e", "inset-y-5 -right-3 w-6 cursor-ew-resize"],
  ];

  const isCut = $derived(crop !== ALL && Object.values(crop).some((edge) => edge % 1 !== 0));
  const isChanged = $derived(isMirrored || turns > 0 || isCut || scale < 1);

  const save = createEditPicture(() => ({
    mutation: { meta: { isAboutFiles: true }, onSuccess: ({ id }) => finish(id) },
  }));
  function send() {
    const { left, top, right, bottom } = crop;
    save.mutate({
      id: item.id,
      data: {
        version: item.version!,
        isMirrored,
        turns,
        crop: isCut ? { left, top, width: right - left, height: bottom - top } : null,
        width: part && scale < 1 ? pixels(part.width) : null,
      },
    });
  }
  async function finish(id: string) {
    await askNow();
    const isSame = id === item.id;
    if (isSame) {
      // The new one is there before this closes, so nothing blinks.
      const file = Object.assign(new Image(), { src: source.file(id, now.version) });
      await file.decode().catch(() => undefined);
    }
    const back = () =>
      restoreVersion(id, item.version!).then(askNow, (error: Error) => tell({ error }));
    tell({
      text: isSame ? m.edit_saved() : m.edit_saved_beside(),
      action: isSame ? { text: m.undo(), run: () => void back() } : undefined,
    });
    onclose(id);
  }
  $effect(() => {
    if (save.error) tell({ error: save.error });
  });
</script>

{#snippet side(label: string, value: number, now: number)}
  <input
    type="number"
    aria-label={label}
    min="1"
    max={Math.round(value)}
    value={now}
    onchange={(event) => {
      const wanted = event.currentTarget.valueAsNumber || now;
      scale = Math.min(1, Math.max(1, wanted) / value);
      event.currentTarget.value = String(pixels(value));
    }}
    class="h-11.5 w-19 [appearance:textfield] rounded-control border border-field bg-paper px-2 text-center max-tablet:text-[1rem] [&::-webkit-inner-spin-button]:hidden"
  />
{/snippet}

<!-- Over the viewer, which has the new picture already when this goes away. -->
<div class="absolute inset-0 z-10 flex flex-col">
  <div
    class="flex min-h-[calc(3.5rem+var(--safe-top))] items-center gap-1 bg-paper px-2 pt-(--safe-top) tablet:min-h-19 tablet:px-4"
  >
    <IconButton
      icon={X}
      size={21}
      label={m.cancel()}
      class="hover:bg-soft"
      onclick={() => onclose()}
    />
    <h2 class="ms-2 min-w-0 flex-1 truncate text-name font-semibold">{m.edit_picture()}</h2>
    <Button look="main" disabled={!isChanged} busy={save.isPending} onclick={send}>
      {m.save()}
    </Button>
  </div>

  <div class="min-h-0 flex-1 overflow-hidden bg-night p-6">
    <div class="@container-size grid size-full">
      <div
        bind:this={paper}
        style:--ratio={ratio}
        class={[
          "@container-size relative m-auto aspect-(--ratio) w-[min(100cqw,100cqh*var(--ratio))]",
          !isThere && "invisible",
        ]}
      >
        <img
          {src}
          alt={item.name}
          draggable="false"
          class="absolute top-1/2 left-1/2 max-w-none -translate-1/2 bg-white"
          style:width={isSideways ? "100cqh" : "100cqw"}
          style:height={isSideways ? "100cqw" : "100cqh"}
          style:rotate="{turns * 90}deg"
          style:scale="{isMirrored ? -1 : 1} 1"
          onload={({ currentTarget }) => {
            seen = sizeOf(currentTarget as HTMLImageElement);
            isThere = true;
          }}
        />
        <!-- What goes away is dark. The frame lies on top, because its corners reach over the edge. -->
        {#each [true, false] as isShade (isShade)}
          <div class={["absolute inset-0", isShade && "overflow-hidden"]}>
            <!-- svelte-ignore a11y_no_static_element_interactions (its corners have the keyboard) -->
            <div
              style:left="{crop.left * 100}%"
              style:top="{crop.top * 100}%"
              style:width="{(crop.right - crop.left) * 100}%"
              style:height="{(crop.bottom - crop.top) * 100}%"
              class={[
                "absolute",
                isShade
                  ? "shadow-[0_0_0_100vmax_rgb(10_13_20/0.65)]"
                  : "cursor-move touch-none outline-2 outline-white",
              ]}
              data-handle=""
              onpointerdown={isShade ? undefined : onpointerdown}
              {onpointermove}
              onpointerup={letGo}
              onpointercancel={letGo}
            >
              {#if !isShade}
                {#each edges as [handle, place] (handle)}
                  <div data-handle={handle} class={["absolute", place]}></div>
                {/each}
                {#each corners as [handle, place, label] (handle)}
                  <button
                    type="button"
                    data-handle={handle}
                    aria-label={label()}
                    onkeydown={(event) => onkeydown(event, handle)}
                    class={[
                      "absolute grid size-11 -translate-1/2 place-items-center rounded-full outline-white",
                      "before:pointer-events-none before:size-4 before:rounded-full before:bg-white before:shadow-float",
                      place,
                    ]}
                  ></button>
                {/each}
              {/if}
            </div>
          </div>
        {/each}
      </div>
    </div>
  </div>

  <div
    class="flex flex-wrap items-center justify-center gap-x-1 bg-paper px-2 pt-1.5 pb-[calc(0.375rem+var(--safe-bottom))]"
  >
    <IconButton icon={RotateLeft} size={21} label={m.rotate_left()} onclick={() => turn(3)} />
    <IconButton icon={RotateRight} size={21} label={m.rotate_right()} onclick={() => turn(1)} />
    <IconButton icon={Flip} size={21} label={m.mirror()} onclick={mirror} />
    {#if part}
      <div dir="ltr" class="ms-3 flex items-center gap-2 text-mute">
        {@render side(m.width(), part.width, pixels(part.width))}
        ×
        {@render side(m.height(), part.height, pixels(part.height))}
        <span class="max-tablet:hidden">{m.pixels()}</span>
      </div>
    {/if}
  </div>
</div>
