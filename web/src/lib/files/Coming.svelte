<script lang="ts">
  import { m } from "#lib/texts.ts";
  import { size } from "#lib/size.ts";
  import Mosaic from "#lib/ui/Mosaic.svelte";
  import type { Reading } from "./reading.svelte.ts";

  let {
    coming,
    isMade,
  }: {
    coming?: Reading["coming"];
    /** The server still has to turn it into pages, and nobody knows how long that takes. */
    isMade: boolean;
  } = $props();

  let isSlow = $state(false);
  let isVerySlow = $state(false);
  $effect(() => {
    const slow = setTimeout(() => (isSlow = true), 300);
    const verySlow = setTimeout(() => (isVerySlow = true), 4000);
    return () => [slow, verySlow].forEach(clearTimeout);
  });
  const known = $derived(coming && coming.all > 0 ? coming : undefined);
  const text = $derived(
    known
      ? m.upload_size({ arrived: size(Math.min(known.here, known.all)), all: size(known.all) })
      : m.pages_slow(),
  );
</script>

<!-- Only if a file takes a moment: how much of it is here, or that it still goes on. -->
{#if known ? isSlow : isMade && isVerySlow}
  <div
    class="absolute inset-x-4 bottom-8 z-1 mx-auto grid max-w-80 gap-2.5 rounded-card bg-paper px-5 py-4 text-center text-small text-mute shadow-float transition-opacity starting:opacity-0"
  >
    <Mosaic label={m.loading()} part={known && Math.min(1, known.here / known.all)} {text} />
    <p role={known ? undefined : "status"}>{text}</p>
  </div>
{/if}
