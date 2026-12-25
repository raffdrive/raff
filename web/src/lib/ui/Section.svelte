<script lang="ts">
  import type { Snippet } from "svelte";

  let { title, text, children }: { title: string; text?: string; children: Snippet } = $props();
</script>

<section class="mt-10 max-w-160">
  <h2 class="text-subtitle font-semibold">{title}</h2>
  {#if text}<p class="mt-1 max-w-[65ch] text-mute">{text}</p>{/if}
  <div class="mt-3">{@render children()}</div>
</section>
