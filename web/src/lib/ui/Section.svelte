<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    id,
    title,
    text,
    children,
  }: {
    /** For a link that leads here. */
    id?: string;
    title: string;
    text?: string;
    children: Snippet;
  } = $props();

  const uid = $props.id();
</script>

<!-- Settings that belong together stand on one panel. -->
<section {id} aria-labelledby="{uid}-title" class="mt-8 max-w-160 scroll-mt-20">
  <h2 id="{uid}-title" class="text-subtitle font-semibold">{title}</h2>
  {#if text}<p class="mt-1 max-w-[65ch] text-mute">{text}</p>{/if}
  <div class="mt-3 rounded-panel bg-panel px-4 py-1">{@render children()}</div>
</section>
