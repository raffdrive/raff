<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import type { Item } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import FileIcon from "./FileIcon.svelte";

  let { item, isPicked }: { item: Item; isPicked: boolean } = $props();
</script>

<!-- The icon of a file. It is also where you select it, like in a mail app. -->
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
    <FileIcon {...item} />
    <span
      class="absolute inset-0 hidden place-items-center rounded-icon border-2 border-accent bg-paper text-accent group-hover/mark:grid"
    >
      <Check size={18} strokeWidth={2.5} aria-hidden="true" />
    </span>
  {/if}
</button>
