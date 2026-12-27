<script lang="ts" module>
  /** The last one that came: when it could be seen, and when it was gone. */
  let last: { seenAt: number; goneAt?: number } | undefined;
</script>

<script lang="ts">
  import { onDestroy, type Snippet } from "svelte";
  import { m } from "#lib/paraglide/messages.js";

  let { rows, children }: { rows?: number; children?: Snippet } = $props();

  // If there was one until now, this one goes on without a pause. The first of all is in app.html.
  const now = performance.now();
  const wasSeen = !!last && last.seenAt < now && now - (last.goneAt ?? now) < 50;
  const goesOn = wasSeen || !!document.getElementById("frame");
  const mine: typeof last = { seenAt: goesOn ? now : now + 100 };
  last = mine;
  onDestroy(() => (mine.goneAt = performance.now()));
</script>

<!-- What is still on its way, in the shape it will have. Without a shape of its own: lines of a list. -->
<div class={goesOn ? "skeleton-now" : "skeleton"} role="status" aria-label={m.loading()}>
  {#if children}
    {@render children()}
  {:else}
    {#each { length: rows ?? 1 }}
      <div class="border-t border-line py-2.5 first:border-0">
        <div class="flex h-11.5 items-center gap-4">
          <span class="bone size-5.25"></span>
          <span class="grid min-w-0 flex-1 gap-2.5">
            <span class="bone h-3 w-2/5"></span>
            <span class="bone h-2.5 w-3/5"></span>
          </span>
          <span class="bone h-3 w-14"></span>
        </div>
      </div>
    {/each}
  {/if}
</div>
