<script lang="ts">
  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import { explain } from "#lib/problem.ts";

  let { error, text }: { error?: Error | null; text?: string } = $props();
  const words = $derived(error ? explain(error) : text);
</script>

<!-- Always there, so a screen reader notices when something appears in it. -->
<div role="alert" class="empty:absolute">
  {#if words}
    <p class="flex gap-2 text-danger wrap-anywhere">
      <CircleAlert size={19} strokeWidth={1.75} class="mt-0.5 shrink-0" aria-hidden="true" />
      {words}
    </p>
  {/if}
</div>
