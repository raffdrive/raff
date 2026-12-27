<script lang="ts">
  import { createQuery } from "@tanstack/svelte-query";
  import { m } from "#lib/paraglide/messages.js";
  import Skeleton from "#lib/ui/Skeleton.svelte";

  let { src, bytes, onfail }: { src: string; bytes: number; onfail: () => void } = $props();

  /** Nobody reads more than this in a browser, and showing it would take long. */
  const MOST = 1_000_000;
  const text = createQuery(() => ({
    queryKey: ["text", src],
    queryFn: async ({ signal }) => {
      const headers = bytes > MOST ? { range: `bytes=0-${MOST - 1}` } : undefined;
      const answer = await fetch(src, { signal, headers });
      if (!answer.ok) throw new Error();
      return new TextDecoder().decode(await answer.arrayBuffer());
    },
    gcTime: 60_000,
  }));
  $effect(() => {
    if (text.error) onfail();
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex (a long text can be scrolled with the keyboard) -->
<div
  tabindex="0"
  data-scrolls
  class="h-full overflow-auto overscroll-contain p-4 outline-offset-[-3px] tablet:p-8"
>
  <div class="mx-auto max-w-220 rounded-card bg-paper p-5">
    {#if text.data !== undefined}
      <pre dir="auto" class="font-mono text-small whitespace-pre-wrap wrap-anywhere">{
        text.data
      }</pre>
      {#if bytes > MOST}<p class="mt-5 text-mute">{m.text_more()}</p>{/if}
    {:else}
      <Skeleton>
        {#each [70, 90, 55, 80, 35] as width (width)}
          <span class="bone mb-3 h-3" style:width="{width}%"></span>
        {/each}
      </Skeleton>
    {/if}
  </div>
</div>
