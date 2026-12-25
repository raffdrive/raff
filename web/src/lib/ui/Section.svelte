<script lang="ts">
  import type { Snippet } from "svelte";

  let { title, text, children }: { title: string; text?: string; children: Snippet } = $props();
</script>

<!-- Settings that belong together stand on one panel. -->
<section class="mt-8 max-w-160">
  <h2 class="text-subtitle font-semibold">{title}</h2>
  {#if text}<p class="mt-1 max-w-[65ch] text-mute">{text}</p>{/if}
  <div class="mt-3 rounded-panel bg-panel px-4 py-1">{@render children()}</div>
</section>
