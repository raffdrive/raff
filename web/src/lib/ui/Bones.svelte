<script lang="ts">
  import type { Snippet } from "svelte";
  import { m } from "#lib/paraglide/messages.js";

  let { rows, children }: { rows?: number; children?: Snippet } = $props();

  // The first moment of the app has bones already, see app.html. These go on without a pause.
  const isFirst = !!document.getElementById("frame");
</script>

<!-- What is still on its way, in the shape it will have. Without a shape of its own: lines of a list. -->
<div class={isFirst ? "bones-now" : "bones"} role="status" aria-label={m.loading()}>
  {#if children}
    {@render children()}
  {:else}
    {#each { length: rows ?? 1 }}
      <div class="border-b border-line py-2.5 last:border-0">
        <div class="flex h-11.5 items-center gap-4">
          <span class="bone size-5.25"></span>
          <span class="grid min-w-0 flex-1 gap-2.5">
            <span class="bone h-3 w-2/5"></span>
            <span class="bone h-2.5 w-3/5"></span>
          </span>
          <span class="bone h-11.5 w-22 rounded-control"></span>
        </div>
      </div>
    {/each}
  {/if}
</div>
