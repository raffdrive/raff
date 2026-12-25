<script lang="ts">
  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import { explain } from "#lib/problem.ts";

  let { error }: { error: Error | null } = $props();
</script>

<!-- Always there, so a screen reader notices when something appears in it. -->
<div role="alert" class="empty:-mt-5">
  {#if error}
    <p class="flex gap-2 text-danger">
      <CircleAlert size={19} strokeWidth={1.75} class="mt-0.5 shrink-0" aria-hidden="true" />
      {explain(error)}
    </p>
  {/if}
</div>
