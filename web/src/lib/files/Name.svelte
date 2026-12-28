<script lang="ts">
  import type { Line } from "./actions.ts";
  import type { Place } from "./entries.ts";
  import { split } from "./kinds.ts";

  let { item, place }: { item: Line; place: Place } = $props();

  // Of a long name the middle goes, not the ending: that says what it is.
  const [stem, ending] = $derived(item.isFolder ? [item.name, ""] : split(item.name));
</script>

<!-- What is in the bin does not open. -->
<svelte:element
  this={place.about === "trash" ? "span" : "a"}
  href={place.about === "trash" ? undefined : place.hrefOf(item)}
  aria-label={place.about === "trash" ? undefined : item.name}
  title={item.name}
  tabindex="-1"
  draggable="false"
  data-open={place.about === "trash" ? undefined : ""}
  data-sveltekit-preload-data={item.isFolder ? undefined : "off"}
  class="flex w-fit max-w-full min-w-0 rounded-icon text-name font-medium [a]:hover:underline"
>
  <bdi class="flex min-w-0">
    <!-- Nothing in between, or it is read and copied with a space. -->
    <span class="truncate whitespace-pre">{stem}</span><span class="shrink-0 whitespace-pre">
      {ending}
    </span>
  </bdi>
</svelte:element>
