<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import { m } from "#lib/paraglide/messages.js";
  import type { Line, Source } from "./actions.ts";
  import FileIcon from "./FileIcon.svelte";
  import Picture from "./Picture.svelte";

  let {
    item,
    isPicked,
    source,
  }: {
    item: Line;
    isPicked: boolean;
    /** With it, a photo shows itself. */
    source?: Source;
  } = $props();
</script>

<!-- The icon of a file, or a photo itself. It is also where you select it, like in a mail app. -->
<button
  type="button"
  role="checkbox"
  tabindex="-1"
  aria-checked={isPicked}
  aria-label={m.select({ name: item.name })}
  data-pick
  class="group/mark relative grid aspect-square w-full place-items-center rounded-icon after:absolute after:-inset-1.5"
>
  {#if isPicked}
    <span class="absolute inset-0 grid place-items-center rounded-icon bg-button text-button-ink">
      <Check size={20} strokeWidth={2.5} aria-hidden="true" />
    </span>
  {:else}
    {#if source}
      <Picture {item} {source} />
    {:else}
      <FileIcon {...item} />
    {/if}
    <span
      class="absolute inset-0 hidden place-items-center rounded-icon border-2 border-accent bg-paper text-accent group-hover/mark:grid"
    >
      <Check size={18} strokeWidth={2.5} aria-hidden="true" />
    </span>
  {/if}
</button>
